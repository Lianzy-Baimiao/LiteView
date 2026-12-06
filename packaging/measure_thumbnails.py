"""Local, opt-in Windows release comparison for the folder thumbnail strip.

Uses LiteView's existing replay interface and isolated config directories. Generates
synthetic image fixtures; never opens or changes a user's picture collection. The
scripted waits repaint, so final idle is sampled after the script has exhausted.
"""
import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import random
import re
import statistics
import subprocess
import time

import psutil
from PIL import Image, ImageDraw, ImageOps


class Counters(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
        (name, ctypes.c_size_t) for name in (
            "peak_ws", "ws", "peak_paged", "paged", "peak_nonpaged", "nonpaged",
            "commit", "peak_commit", "private", "private_ws", "shared_commit")]


kernel = ctypes.WinDLL("kernel32", use_last_error=True)
kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
kernel.OpenProcess.restype = wintypes.HANDLE
kernel.K32GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD]
kernel.QueryProcessCycleTime.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_ulonglong)]
kernel.CloseHandle.argtypes = [wintypes.HANDLE]
user = ctypes.WinDLL("user32", use_last_error=True)
user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]


def close_own_window(pid):
    callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    @callback_type
    def visit(hwnd, _):
        window_pid = wintypes.DWORD()
        user.GetWindowThreadProcessId(hwnd, ctypes.byref(window_pid))
        if window_pid.value == pid:
            user.PostMessageW(hwnd, 0x0010, 0, 0)  # WM_CLOSE, only the test child
        return True
    user.EnumWindows(visit, 0)


def fixtures(root):
    manifest = root / "fixtures.json"
    if manifest.exists():
        return json.loads(manifest.read_text(encoding="utf-8"))
    root.mkdir(parents=True, exist_ok=True)
    rng = random.Random(102026)
    noise = Image.frombytes("RGB", (640, 480), rng.randbytes(640 * 480 * 3))
    base = noise.resize((4000, 3000), Image.Resampling.BILINEAR)
    details = {}
    for case, count in [("jpeg", 32), ("png", 12), ("animation", 16)]:
        directory = root / case
        directory.mkdir(exist_ok=True)
        for i in range(count):
            if case == "animation":
                frames = []
                for frame in range(24):
                    im = Image.new("RGB", (480, 320), (20 + i * 7, 38, 65))
                    draw = ImageDraw.Draw(im)
                    draw.ellipse((frame * 14, 90, frame * 14 + 90, 180), fill=(245, 140, i * 10))
                    draw.text((12, 12), f"Image {i:02} / Frame {frame:02}", fill="white")
                    frames.append(im)
                frames[0].save(directory / f"{i:03}.gif", save_all=True, append_images=frames[1:], duration=40, loop=0)
            else:
                im = ImageOps.mirror(base) if i % 2 else base.copy()
                draw = ImageDraw.Draw(im)
                draw.rectangle((100 + i * 50, 300, 1500 + i * 50, 1800), fill=(i * 7, 80, 220 - i * 5))
                draw.text((150, 100), f"Synthetic {case} {i:03} 12MP", fill="white", font_size=90)
                path = directory / f"{i:03}.{case if case == 'png' else 'jpg'}"
                im.save(path, **({"quality": 90} if case == "jpeg" else {"compress_level": 3}))
        files = sorted(directory.iterdir())
        details[case] = {"directory": str(directory), "first": str(files[0]), "count": count,
                         "bytes": sum(p.stat().st_size for p in files),
                         "sha256": {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in files}}
    manifest.write_text(json.dumps(details, indent=2), encoding="utf-8")
    return details


def pct(values, fraction):
    if not values:
        return None
    values = sorted(values)
    return values[min(len(values) - 1, round((len(values) - 1) * fraction))]


def parse_run(directory, samples, exit_code):
    log = (directory / "app.log").read_text(encoding="utf-8", errors="replace")
    marks = {m.group(1): float(m.group(2)) for m in re.finditer(r"trace ([\w-]+)：([\d.]+) ms", log)}
    anchor = re.search(r"\[\s*([\d.]+) ms [^\]]+\] trace before_begin：([\d.]+)", log)
    log_offset = float(anchor.group(2)) - float(anchor.group(1)) if anchor else 0
    decode_at = [float(m.group(1)) + log_offset for m in re.finditer(r"\[\s*([\d.]+) ms [^\]]+\] thumbnail decoded ", log)]
    ready_at = [float(m.group(1)) + log_offset for m in re.finditer(r"\[\s*([\d.]+) ms [^\]]+\] thumbnail batch ready ", log)]
    stages = {}
    profile_path = directory / "profile.json"
    profile = json.loads(profile_path.read_text(encoding="utf-8")) if profile_path.exists() else {}
    for name, begin, end in [("before", "before_begin", "before_end"),
                              ("first", "first_begin", "first_end"),
                              ("warm", "warm_begin", "warm_end"),
                              ("scroll", "scroll_begin", "scroll_end"),
                              ("idle", "idle_begin", None)]:
        if begin not in marks:
            continue
        a = marks[begin] + (500 if name == "idle" else 0)
        # Stop before WM_CLOSE: shutdown serializes profiling/settings and must
        # not be charged to idle CPU (only the candidate has a profile writer).
        b = marks[begin] + 2500 if name == "idle" else marks.get(end, float("inf"))
        subset = [s for s in samples if a <= s["ms"] <= b]
        if len(subset) < 2:
            continue
        first, last = subset[0], subset[-1]
        frames = [us for ms, us in profile.get("samples_ms_us", []) if a <= ms <= b]
        stages[name] = {
            "duration_ms": last["ms"] - first["ms"],
            "cpu_ms": last["cpu_ms"] - first["cpu_ms"],
            "cpu_one_core_percent": 100 * (last["cpu_ms"] - first["cpu_ms"]) / (last["ms"] - first["ms"]),
            "cpu_mcycles": (last["cpu_cycles"] - first["cpu_cycles"]) / 1_000_000 if "cpu_cycles" in first else None,
            "private_ws_median_mib": statistics.median(s["private_ws_mib"] for s in subset),
            "private_ws_peak_mib": max(s["private_ws_mib"] for s in subset),
            "commit_median_mib": statistics.median(s["commit_mib"] for s in subset),
            "commit_peak_mib": max(s["commit_mib"] for s in subset),
            "read_mib": (last["read_bytes"] - first["read_bytes"]) / 1048576,
            "ui_update_p50_us": pct(frames, .50), "ui_update_p95_us": pct(frames, .95), "ui_frames": len(frames),
            "thumbnail_decodes": sum(a <= ms <= b for ms in decode_at),
            "thumbnail_batches": sum(a <= ms <= b for ms in ready_at),
        }
    first_image = re.search(r"启动 ([\d.]+) ms[^\n]*?(?:图|image)", log)
    navigation = re.search(r"trace navigation_end：[^\n]*当前 ([^\r\n]+)", log)
    load_states = re.findall(r"image-state (shown|error)", log)
    return {"exit_code": exit_code, "marks": marks, "stages": stages,
            "thumbnails": profile.get("thumbnails"),
            "batches_ms": [float(v) for v in re.findall(r"thumbnail batch ready ([\d.]+) ms", log)],
            "decode_ms": [float(v) for v in re.findall(r"thumbnail decoded .*? ([\d.]+) ms bytes=", log)],
            "first_image_ms": float(first_image.group(1)) if first_image else None,
            "navigation_file": navigation.group(1) if navigation else None,
            "navigation_shown": bool(load_states and load_states[-1] == "shown"),
            "navigation_replay_ms": marks.get("navigation_end", 0) - marks.get("navigation_begin", 0),
            "process_peak_commit_mib": max((s["peak_commit_mib"] for s in samples), default=0)}


def run(binary, output, case, enabled, expanded, round_no, capture=False):
    name = f"{case['name']}-{binary['name']}-{'on' if enabled else 'off'}-{'expanded' if expanded else 'hidden'}-{round_no}"
    directory = output / name
    directory.mkdir(parents=True, exist_ok=False)
    config = directory / "config"
    config.mkdir()
    settings = {
        "single_instance": False, "ask_default_app": False, "sort_explorer": False,
        "thumbnail_strip": enabled, "language": "ZhCn", "theme": "Dark", "smooth_zoom": False,
        "fit_window": False, "preload": 1, "anim_autoplay": True,
        "window": {"pos": [20, 20], "size": [1000, 650], "maximized": False},
    }
    (config / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
    position = "500 640" if expanded else "500 300"
    strip_y = 490 if case["name"] == "animation" else 530
    steps = ["waitimage", "move 500 300", "wait 1300", "trace before_begin", "wait 1000", "trace before_end",
             "trace first_begin", f"move {position}", "wait 5000", "trace first_end"]
    if capture:
        steps += [f"shot {(directory / 'first.png').as_posix()}", "wait 100"]
    steps += ["move 500 300", "wait 400", "trace warm_begin", f"move {position}", "wait 1000", "trace warm_end",
              "trace scroll_begin", f"move 500 {strip_y}" if expanded else "move 500 300"]
    # Do not feed wheel to the disabled app (which would zoom the main picture).
    if expanded and enabled:
        steps += ["wheel -12", "wait 800", "wheel -12", "wait 800", "wheel 24", "wait 800"]
    else:
        steps += ["wait 2400"]
    steps += ["trace scroll_end"]
    if enabled and expanded:
        # Item 1 at offset zero: 50px strip origin + 7px padding + 1.5 * 104px.
        steps += [f"move 213 {strip_y}", "wait 150", f"down 213 {strip_y}", "trace navigation_begin", "up"]
    else:
        steps += ["trace navigation_begin", "key right"]
    steps += ["waitloaded", "trace navigation_end", "move 500 300", "wait 500", "trace idle_begin"]
    script = directory / "replay.txt"
    script.write_text("\n".join(steps), encoding="utf-8")
    env = {**os.environ, "LITEVIEW_CONFIG_DIR": str(config), "LITEVIEW_SCRIPT": str(script),
           "LITEVIEW_LOG": str(directory / "app.log"), "LITEVIEW_LOG_LEVEL": "debug",
           "LITEVIEW_PROFILE": str(directory / "profile.json")}
    proc = subprocess.Popen([str(binary["path"]), case["first"]], cwd=directory, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    process = psutil.Process(proc.pid)
    created = process.create_time()
    handle = kernel.OpenProcess(0x0410, False, proc.pid)
    if not handle:
        proc.terminate()
        proc.wait()
        raise ctypes.WinError(ctypes.get_last_error())
    samples = []
    idle_at = None
    close_at = None
    started = time.monotonic()
    try:
        while proc.poll() is None:
            now = time.monotonic()
            if now - started > 50:
                raise TimeoutError(name)
            try:
                counters = Counters()
                counters.cb = ctypes.sizeof(counters)
                if not kernel.K32GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb):
                    raise ctypes.WinError(ctypes.get_last_error())
                cpu = process.cpu_times()
                cycles = ctypes.c_ulonglong()
                if not kernel.QueryProcessCycleTime(handle, ctypes.byref(cycles)):
                    raise ctypes.WinError(ctypes.get_last_error())
                io = process.io_counters()
                samples.append({"ms": (time.time() - created) * 1000, "cpu_ms": (cpu.user + cpu.system) * 1000,
                                "cpu_cycles": cycles.value,
                                "private_ws_mib": counters.private_ws / 1048576, "commit_mib": counters.private / 1048576,
                                "peak_commit_mib": counters.peak_commit / 1048576, "read_bytes": io.read_bytes})
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                break
            if idle_at is None and (directory / "app.log").exists():
                if "trace idle_begin" in (directory / "app.log").read_text(encoding="utf-8", errors="replace"):
                    idle_at = now
            if idle_at is not None and now - idle_at > 3 and close_at is None:
                close_own_window(proc.pid)
                close_at = now
            if close_at is not None and now - close_at > 5:
                raise TimeoutError("close " + name)
            time.sleep(.02)
        code = proc.wait(timeout=5)
    finally:
        kernel.CloseHandle(handle)
        if proc.poll() is None:
            proc.kill()
            proc.wait()
    (directory / "samples.json").write_text(json.dumps(samples), encoding="utf-8")
    result = {"name": name, "case": case["name"], "binary": binary["name"], "enabled": enabled,
              "expanded": expanded, "round": round_no, **parse_run(directory, samples, code)}
    (directory / "result.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    if code != 0 or not result["marks"].get("idle_begin"):
        raise RuntimeError(f"Incomplete replay: {name}, exit={code}")
    if not result["navigation_shown"] or not result["navigation_file"] or not result["navigation_file"].startswith("001."):
        raise RuntimeError(f"Navigation did not reach image 001: {name}: {result['navigation_file']}")
    if binary["name"] == "candidate":
        stats = result["thumbnails"]
        if stats is None:
            raise RuntimeError(f"Missing candidate profile: {name}")
        if not enabled or not expanded:
            if stats["workers_started"] or stats["decoded"] or stats["bytes"]:
                raise RuntimeError(f"Hidden/disabled strip performed work: {name}: {stats}")
        elif not result["batches_ms"] or not stats["decoded"] or stats["failed"]:
            raise RuntimeError(f"Expanded strip never completed a batch: {name}")
        elif not result["stages"]["first"]["thumbnail_batches"] or result["stages"]["warm"]["thumbnail_decodes"]:
            raise RuntimeError(f"First batch was incomplete or warm hover decoded again: {name}")
        if stats["bytes"] > 4 * 1048576 or stats["entries"] > 24:
            raise RuntimeError(f"Thumbnail cache exceeded its budget: {name}: {stats}")
    print(json.dumps({"completed": name, "batches_ms": result["batches_ms"], "idle": result["stages"].get("idle")}), flush=True)
    return result


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--baseline", type=Path)
    ap.add_argument("--candidate", type=Path)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--fixtures", type=Path, required=True)
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--cases", nargs="+", default=["jpeg"])
    ap.add_argument("--generate-only", action="store_true")
    ap.add_argument("--candidate-only", action="store_true")
    ap.add_argument("--expanded-only", action="store_true", help="Pilot the enabled candidate scenario only")
    ap.add_argument("--compare-feature-only", action="store_true", help="Compare off and expanded in the same candidate binary")
    args = ap.parse_args()
    collection = fixtures(args.fixtures.resolve())
    if args.generate_only:
        print(json.dumps({k: {n: v for n, v in d.items() if n != "sha256"} for k, d in collection.items()}, indent=2))
        return
    binaries = {name: {"name": name, "path": path.resolve()} for name, path in [("main", args.baseline), ("candidate", args.candidate)] if path}
    output = args.out.resolve()
    output.mkdir(parents=True, exist_ok=False)
    manifest = {"platform": psutil.WINDOWS, "logical_cpus": psutil.cpu_count(), "ram_bytes": psutil.virtual_memory().total,
                "screen": [user.GetSystemMetrics(0), user.GetSystemMetrics(1)], "dpi": user.GetDpiForSystem(),
                "binaries": {k: {"path": str(v["path"]), "sha256": hashlib.sha256(v["path"].read_bytes()).hexdigest(), "bytes": v["path"].stat().st_size} for k, v in binaries.items()},
                "scope": "Synthetic local files; OS file cache is not flushed; replay waits repaint; final idle has no scripted timer; UI update excludes GPU/present."}
    (output / "environment.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    results = []
    scenarios = [("candidate", False, True), ("candidate", True, False), ("candidate", True, True)]
    if not args.candidate_only:
        scenarios.insert(0, ("main", False, True))
    if args.expanded_only:
        scenarios = [("candidate", True, True)]
    if args.compare_feature_only:
        scenarios = [("candidate", False, True), ("candidate", True, True)]
    for round_no in range(args.rounds):
        order = scenarios[round_no % len(scenarios):] + scenarios[:round_no % len(scenarios)]
        for case_name in args.cases:
            case = {"name": case_name, **collection[case_name]}
            for binary, enabled, expanded in order:
                results.append(run(binaries[binary], output, case, enabled, expanded, round_no, capture=round_no == 0))
                (output / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
