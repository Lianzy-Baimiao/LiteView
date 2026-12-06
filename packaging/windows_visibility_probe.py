"""Check ordinary, unscripted startup on the interactive Windows desktop.

Uses isolated settings and closes only its own processes. Test windows are visible.
"""
import argparse
import ctypes as c
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import subprocess
import time
import uuid

u = c.WinDLL("user32", use_last_error=True)
u.SetProcessDpiAwarenessContext.argtypes = [c.c_void_p]
u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
u.MonitorFromWindow.argtypes = [w.HWND, w.DWORD]
u.MonitorFromWindow.restype = w.HANDLE
u.GetWindowRect.argtypes = [w.HWND, c.POINTER(w.RECT)]
u.IsWindowVisible.argtypes = [w.HWND]
u.IsIconic.argtypes = [w.HWND]
u.IsZoomed.argtypes = [w.HWND]
u.GetDpiForWindow.argtypes = [w.HWND]
u.GetDpiForWindow.restype = w.UINT
u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
u.ShowWindowAsync.argtypes = [w.HWND, c.c_int]


def windows(pid):
    rows = []

    @c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def visit(hwnd, _):
        owner = w.DWORD()
        u.GetWindowThreadProcessId(hwnd, c.byref(owner))
        if owner.value != pid:
            return True
        cls = c.create_unicode_buffer(256)
        u.GetClassNameW(hwnd, cls, len(cls))
        if cls.value != "Window Class":
            return True
        rect = w.RECT()
        u.GetWindowRect(hwnd, c.byref(rect))
        rows.append({"hwnd": hwnd, "dpi": u.GetDpiForWindow(hwnd), "visible": bool(u.IsWindowVisible(hwnd)),
                     "minimized": bool(u.IsIconic(hwnd)),
                     "on_monitor": bool(u.MonitorFromWindow(hwnd, 0)),
                     "rect": [rect.left, rect.top, rect.right, rect.bottom]})
        return True

    u.EnumWindows(visit, 0)
    return rows


def usable(row):
    r = row["rect"]
    return (row["visible"] and not row["minimized"] and row["on_monitor"]
            and r[2] - r[0] > 100 and r[3] - r[1] > 100)


def probe(binary, directory, window):
    config = directory / "config"
    config.mkdir(parents=True)
    settings = {"single_instance": True, "ask_default_app": False, "window": window}
    (config / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("LITEVIEW_")}
    env.update(LITEVIEW_CONFIG_DIR=str(config), LITEVIEW_LOG=str(directory / "app.log"),
               USERNAME="LiteViewVisibility" + uuid.uuid4().hex)
    process = subprocess.Popen([str(binary)], cwd=binary.parent, env=env)
    result = {"pid": process.pid, "requested_window": window}
    try:
        deadline = time.monotonic() + 10
        rows = []
        while time.monotonic() < deadline and process.poll() is None:
            rows = windows(process.pid)
            if any(row["visible"] for row in rows):
                time.sleep(0.3)
                rows = windows(process.pid)
                break
            time.sleep(0.05)
        result["startup_windows"] = rows
        assert any(map(usable, rows)), "No visible, restored main window intersects a monitor"
        main = next(row for row in rows if usable(row))
        if window.get("pos") == [80, 80] and not window.get("maximized"):
            expected = [round(p * main["dpi"] / 96) for p in window["pos"]]
            assert all(abs(actual - want) <= 1 for actual, want in zip(main["rect"][:2], expected)), "An already visible saved position moved"
        if window.get("maximized"):
            assert u.IsZoomed(main["hwnd"]), "Saved maximized state was lost"
            u.ShowWindowAsync(main["hwnd"], 9)
            deadline = time.monotonic() + 2
            while u.IsZoomed(main["hwnd"]) and time.monotonic() < deadline:
                time.sleep(0.05)
            result["unmaximized_windows"] = windows(process.pid)
            assert not u.IsZoomed(main["hwnd"]), "Test did not restore normal size"
            assert any(map(usable, result["unmaximized_windows"])), "Restoring normal size lost the window"
        u.ShowWindowAsync(main["hwnd"], 6)
        deadline = time.monotonic() + 2
        while not u.IsIconic(main["hwnd"]) and time.monotonic() < deadline:
            time.sleep(0.05)
        assert u.IsIconic(main["hwnd"]), "Test did not minimize its window"
        u.ShowWindowAsync(main["hwnd"], 9)
        deadline = time.monotonic() + 2
        while u.IsIconic(main["hwnd"]) and time.monotonic() < deadline:
            time.sleep(0.05)
        restored = windows(process.pid)
        result["restored_windows"] = restored
        assert any(map(usable, restored)), "Minimize/restore lost the window"
        result["passed"] = True
    except AssertionError as error:
        result.update(passed=False, error=str(error))
    finally:
        for row in windows(process.pid):
            u.PostMessageW(row["hwnd"], 0x0010, 0, 0)
        try:
            result["exit_code"] = process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            result.update(passed=False, error="Test process did not close")
        if result.get("exit_code") != 0:
            result["passed"] = False
        (directory / "result.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--case", choices=["saved-offscreen", "all"], default="all")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    root = args.out.resolve()
    root.mkdir(parents=True, exist_ok=False)
    right = u.GetSystemMetrics(76) + u.GetSystemMetrics(78)
    bottom = u.GetSystemMetrics(77) + u.GetSystemMetrics(79)
    left = u.GetSystemMetrics(76)
    cases = {
        "saved-offscreen": {"pos": [right + 91, bottom + 979], "size": [267, 267], "borderless": True},
        "decorated-offscreen": {"pos": [right + 91, bottom + 979], "size": [800, 600], "borderless": False},
        "negative-offscreen": {"pos": [left - 2000, -2000], "size": [267, 267], "borderless": True},
        "visible-position": {"pos": [80, 80], "size": [600, 400], "borderless": True},
        "fresh-settings": {},
        "maximized-offscreen": {"pos": [right + 91, bottom + 979], "size": [800, 600], "maximized": True},
    }
    if args.case != "all":
        cases = {args.case: cases[args.case]}
    results = {name: probe(binary, root / name, window) for name, window in cases.items()}
    (root / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    for name, result in results.items():
        print(name, "PASS" if result["passed"] else "FAIL", result.get("error", ""))
    return 0 if all(result["passed"] for result in results.values()) else 1


if __name__ == "__main__":
    raise SystemExit(main())
