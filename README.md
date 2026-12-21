# <img src="assets/app.png" alt="" width="36" align="absmiddle"> LiteView

**English** · [简体中文](README.zh-CN.md)

[![MIT License](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](LICENSE)
[![Support on Afdian](https://img.shields.io/badge/Support-Afdian-946ce6?style=flat-square)](https://ifdian.net/a/lianzy)

LiteView is a lightweight, offline image viewer and editor written in Rust. Browse photos in a folder, compare details at the same zoom level, or cover private information before sharing a screenshot. Press **E** to edit or **M** to redact in the same window. LiteView runs without ads or a background service.

**[Microsoft Store](https://apps.microsoft.com/detail/9PCG7D394JFC)** · **[Download from GitHub](https://github.com/Lianzy-Baimiao/LiteView/releases/latest)** · [Installation](docs/INSTALL.md#english-quick-start) · [Shortcuts](#shortcuts)

![LiteView showing a mountain lake at 100% with the floating toolbar visible](docs/images/readme-v1.19.0/viewer.png)

## Browse a folder

- Use **←** and **→** to move between images. Hold either key to keep going. In **Settings → Viewing**, set the interval from 100 to 2,000 ms or reverse the wheel direction independently for zooming, browsing images and scrolling thumbnails.
- Move the pointer to the bottom to reveal the toolbar. Turn on thumbnails, then scroll or drag the strip and click a preview to jump to that image. **Always show the bottom toolbar** also keeps the thumbnail strip visible. Lock zoom to compare pictures of the same size at the same position.
- On Windows, press **F5** after changing the sort order in File Explorer. LiteView can follow the order in a regular folder. Search results, libraries and other file managers may fall back to sorting by name.
- When a full image exceeds the memory budget, **Load reduced preview** can open a read-only view of some static PNGs and, on Windows, baseline JPEGs. The source file must be at most 128 MiB. The preview is limited to 2,048 pixels on the long side. [Memory measurements (Chinese)](docs/performance-1.18.md)

## Edit and redact

Press **E** to crop, straighten, resize, rotate or annotate a still image. Choose a preset or enter a custom crop ratio. Drag the handles to adjust an arrow before committing it.

![Dark editor with an adjustable arrow pointing to snow on the ridge](docs/images/readme-v1.19.0/en-us-editor.png)

Press **M** and choose a brush or rectangle. **Solid** follows the primary color, initially black. Click **Cover color** to pick a separate color, or select **Follow primary** to link them again. Mosaic, blur and smudge have adjustable strength. Saving a redacted image removes EXIF data and embedded thumbnails.

![Light editor with two solid rectangles covering a fictional phone number and email](docs/images/readme-v1.19.0/en-us-redaction.png)

## Work with animations

Play GIF, APNG and animated WebP files, adjust playback speed or pause and step through frames. Right-click to choose **Copy animation file** or **Copy current frame**. By default, **Ctrl+C** copies the original file for GIFs and the current frame for other animations. Keep the source file in place until you paste it. Pause a GIF and click the camera on the playback bar to save the current frame at its original resolution. The default name is `filename-frame.png`, with frames numbered from 1. Choose a different file name from the original animation. LiteView waits for the export to finish before closing.

![A GIF paused on frame 4 of 48 with the timeline and speed controls visible](docs/images/readme-v1.19.0/animation.png)

[Screenshots from the Windows 1.19.0 release](docs/images/README.md) use original artwork and fictional contact details.

## Formats and settings

- Open common bitmap formats, SVG, JPEG XL, embedded RAW previews and flattened PSD images. On Windows, HEIC and AVIF support depends on installed codecs. Silent WebM playback requires the VP9 Video Extensions and supports files up to 64 MiB.
- Choose English or Simplified Chinese in **Settings → General**. Switch between light, dark and system themes. Other windows pick up saved appearance and language settings when they regain focus.
- In **Settings → Viewing**, choose a background color or pin the toolbar. Windows also supports printing and borderless viewing. In the **Window** menu, choose whether to keep the window size fixed or let it follow the image.
- Set **Margin opacity** from 0% to 100% in a floating borderless window. Restart in borderless mode once to enable desktop transparency. Maximized, full-screen and editing windows stay opaque.

## Download and platforms

- **Windows 10 or 11 x64** is the primary platform. [Microsoft Store](https://apps.microsoft.com/detail/9PCG7D394JFC) builds are signed by Microsoft and update automatically after review. [GitHub Releases](https://github.com/Lianzy-Baimiao/LiteView/releases) offers a portable ZIP and a per-user installer that runs without administrator privileges.
- **Linux x64 and macOS Intel or Apple Silicon** packages are built and unit-tested on GitHub Actions. Full desktop testing on these platforms is still pending.
- Each release includes SHA-256 checksums and third-party licenses. GitHub builds are unsigned and macOS builds are unnotarized. See the [installation guide](docs/INSTALL.md#english-quick-start) for first-launch instructions.

## Shortcuts

| Action | Shortcut |
|---|---|
| Open / paste | Ctrl+O / Ctrl+V |
| Previous / next image | ← / → (hold to keep going) or mouse buttons 4 / 5 |
| Switch between wheel zoom and navigation | Middle click |
| Refresh folder order | F5 |
| Fit to window / actual size | Ctrl+0 / Ctrl+1 |
| Full screen / borderless (Windows) | F11 / Ctrl+B |
| Edit / redact | E / M |
| Copy / save | Ctrl+C / Ctrl+S |
| Print (Windows) | Ctrl+P |
| Play or pause animation / previous or next frame | Space / , / . |
| Image info / close the window | I / Esc or Ctrl+W (double-click can close it too, see Settings) |

The table shows the defaults. In **Settings → Shortcuts**, choose viewing or editing, click a shortcut and press a key or mouse button. You can combine the left, right, middle and two side buttons with Ctrl, Shift or Alt. Mouse shortcuts apply on the canvas.

## Building from source

Use Rust 1.95 or newer. The current stable toolchain is recommended.

- On Windows, use the MSVC toolchain with Visual Studio C++ Build Tools. For GNU/MinGW local paths, see [.cargo/config.example.toml](.cargo/config.example.toml).
- Install the build dependencies on Ubuntu.

```sh
sudo apt-get install libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
```

```sh
cargo test --locked --release --lib
cargo clippy --locked --release --all-targets -- -D warnings
cargo build --locked --release
```

Releasing and local packaging are described in [RELEASING](docs/RELEASING.md) (Chinese).

## License

[MIT](LICENSE). Third-party dependencies and icons retain their own licenses. See [third-party notices](THIRD-PARTY-NOTICES.md) and the generated LICENSES.html in release packages.

[Privacy](docs/PRIVACY.md#english) · [Changelog (Chinese)](docs/CHANGELOG.md) · [Roadmap (Chinese)](docs/TODO.md)
