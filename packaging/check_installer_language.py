"""Check the first interactive page of the compiled installer on a private desktop."""

import ctypes as C
from ctypes import wintypes as W
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from windows_startup_probe import clean_environment, run_private, windows_api


# Read controls from the actual wizard, including the body of the license viewer.
PAGES = {
    "zhCN": ("安装", "许可协议", "MIT 许可证", "下一步"),
    "zhTW": ("安裝", "授權合約", "MIT 授權條款", "下一步"),
    "english": ("Setup", "License Agreement", "MIT License", "Next"),
}


def inspect_page(installer, language):
    kernel, user = windows_api()
    user.FindWindowW.argtypes = [W.LPCWSTR, W.LPCWSTR]
    user.FindWindowW.restype = W.HWND
    user.SendMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
    user.SendMessageW.restype = W.LPARAM
    user.GetDlgItem.argtypes = [W.HWND, C.c_int]
    user.GetDlgItem.restype = W.HWND
    user.IsWindowVisible.argtypes = [W.HWND]
    user.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
    user.EnumChildWindows.argtypes = [W.HWND, C.c_void_p, W.LPARAM]

    def caption(handle):
        buf = C.create_unicode_buffer(256)
        user.SendMessageW(handle, 0x000D, len(buf), C.addressof(buf))  # WM_GETTEXT
        return buf.value

    controls = []

    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def collect(handle, _):
        if user.IsWindowVisible(handle):
            controls.append(caption(handle))
        return True

    ui_language = kernel.GetUserDefaultUILanguage()
    expected = language or {0x0804: "zhCN", 0x1004: "zhCN", 0x0404: "zhTW",
                            0x0C04: "zhTW", 0x1404: "zhTW"}.get(ui_language, "english")
    options = [f"/LANG={language}"] if language else []
    proc = subprocess.Popen([installer, "/NORESTART", *options])
    wizard = None
    try:
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline and proc.poll() is None:
            wizard = user.FindWindowW("TWizardForm", None)
            if wizard and user.IsWindowVisible(wizard):
                controls.clear()
                user.EnumChildWindows(wizard, collect, 0)
                if any("MIT " in text for text in controls):
                    break
            time.sleep(0.1)
        if not wizard or not controls:
            raise RuntimeError("Installer did not show the license page")
        title = caption(wizard)
        heading, *labels = PAGES[expected]
        if heading not in title or any(not any(label in s for s in controls) for label in labels):
            raise AssertionError(f"Expected {expected}, saw {title!r} and {controls!r}")
        return f"{language or 'auto'} (UI {ui_language:#06x}): {title}, {labels[0]}"
    finally:
        if wizard:
            user.PostMessageW(wizard, 0x0010, 0, 0)  # WM_CLOSE
        deadline = time.monotonic() + 5
        while proc.poll() is None and time.monotonic() < deadline:
            dialog = user.FindWindowW("#32770", None) or user.FindWindowW("TMessageForm", None)
            yes = user.GetDlgItem(dialog, 6) if dialog else None  # IDYES, cancel setup
            if yes:
                user.PostMessageW(yes, 0x00F5, 0, 0)  # BM_CLICK
            time.sleep(0.1)
        proc.wait(timeout=1)


def check(installer):
    for language in ("", *PAGES):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            report = root / "page.txt"
            result = run_private([sys.executable, "-X", "utf8", Path(__file__).resolve(),
                                  "--worker", installer, language], root, clean_environment(root), 30)
            message = report.read_text(encoding="utf-8") if report.exists() else result["exit_hex"]
            if result["exit_code"] or not report.exists() or not result["input_desktop_unchanged"]:
                raise RuntimeError(f"Installer page check failed: {message}")
            print("PASS", message)


if __name__ == "__main__":
    if sys.argv[1] == "--worker":
        try:
            page = inspect_page(sys.argv[2], sys.argv[3])
        except Exception as exc:
            Path("page.txt").write_text(str(exc), encoding="utf-8")
            raise
        Path("page.txt").write_text(page, encoding="utf-8")
    else:
        check(Path(sys.argv[1]).resolve(strict=True))
