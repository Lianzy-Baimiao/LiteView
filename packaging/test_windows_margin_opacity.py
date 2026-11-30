import json
import os
from pathlib import Path
import tempfile
import unittest

from windows_startup_probe import clean_environment, run_private


@unittest.skipUnless(os.name == "nt" and os.environ.get("LITEVIEW_TEST_BINARY"), "Set LITEVIEW_TEST_BINARY for private-desktop rendering")
class MarginOpacityTests(unittest.TestCase):
    def test_only_the_margin_uses_the_chosen_opacity(self):
        from PIL import Image

        binary = Path(os.environ["LITEVIEW_TEST_BINARY"]).resolve(strict=True)
        with tempfile.TemporaryDirectory(prefix="liteview-opacity-") as directory:
            for transparent, percent, expected_alpha in [(False, 50, 128), (True, None, 0), (True, 0, 0), (True, 50, 128), (True, 100, 255)]:
                with self.subTest(transparent=transparent, percent=percent):
                    root = Path(directory) / f"{transparent}-{percent}"
                    root.mkdir()
                    source = (60, 112, 174)
                    photo = Image.new("RGBA" if transparent else "RGB", (120, 80), (*source, 255) if transparent else source)
                    if transparent:
                        photo.paste((*source, 0), (0, 0, 40, 80))
                        photo.paste((*source, 95), (40, 0, 80, 80))
                    path = root / "photo.png"
                    photo.save(path)
                    settings = {"single_instance": False, "ask_default_app": False, "sort_explorer": False,
                                "window": {"size": [720, 480], "maximized": False, "borderless": True, "borderless_keep_size": True},
                                "background": "Custom", "background_rgb": [68, 148, 202]}
                    if percent is not None:
                        settings["background_opacity"] = percent
                    (root / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
                    env = clean_environment(root)
                    env.update(LITEVIEW_CONFIG_DIR=str(root), LITEVIEW_LOG=str(root / "app.log"),
                               LITEVIEW_SCRIPT="waitloaded;move 80 130;wait 300;shot frame.png;quit")
                    result = run_private([binary, path], root, env, 20)
                    self.assertEqual(result["exit_code"], 0)
                    self.assertTrue(result["private_desktop_observed"] and result["input_desktop_unchanged"])
                    if "无边框窗口透不出桌面（系统合成用不了）" in (root / "app.log").read_text(encoding="utf-8"):
                        self.skipTest("Windows desktop composition unavailable")
                    with Image.open(root / "frame.png") as screenshot:
                        frame = screenshot.convert("RGBA")
                    self.assertEqual(frame.getpixel((55, 135))[3], expected_alpha)
                    center = (frame.width // 2, frame.height // 2)
                    for offset, alpha in [(-40, 0 if transparent else 255), (0, 95 if transparent else 255), (40, 255)]:
                        pixel = frame.getpixel((center[0] + offset, center[1]))
                        self.assertEqual(pixel[3], alpha)
                        if alpha:
                            self.assertLessEqual(max(abs(actual - want) for actual, want in zip(pixel[:3], source)), 3)
