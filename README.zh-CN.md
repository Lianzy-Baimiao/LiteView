# <img src="assets/app.png" alt="" width="36" align="absmiddle"> LiteView 轻量看图

[English](README.md) · **简体中文**

[![MIT 开源协议](https://img.shields.io/badge/开源协议-MIT-blue?style=flat-square)](LICENSE)
[![爱发电](https://img.shields.io/badge/赞赏-爱发电-946ce6?style=flat-square)](https://ifdian.net/a/lianzy)

LiteView 是用 Rust 编写的轻量离线看图工具，无广告和后台常驻服务。打开照片后，可以在同一文件夹连续翻图、锁定缩放比例对比细节，也可以在分享截图前遮住敏感信息。按 **E** 进入编辑，按 **M** 直接打码。

**[微软商店](https://apps.microsoft.com/detail/9PCG7D394JFC)** · **[GitHub 下载](https://github.com/Lianzy-Baimiao/LiteView/releases/latest)** · [安装说明](docs/INSTALL.md) · [快捷键](#快捷键)

![LiteView 深色看图界面，山湖插画以 100% 显示，底部浮动工具栏已展开](docs/images/readme-v1.19.0/viewer.png)

## 浏览文件夹

- 按 **←** 或 **→** 切图，长按连续翻图。在「设置 → 查看」可将翻页间隔设为 100～2000 毫秒，也可以分别反转滚轮缩放、翻图和缩略图滚动方向。
- 鼠标移到窗口底部即可显示工具栏。打开缩略图条后，滚动或拖动浏览，点击缩略图切换。开启「始终显示底部工具栏」后，缩略图条也会常驻。开启锁定缩放后，同尺寸图片会保持相同的比例和位置，方便对比细节。
- 在 Windows 资源管理器里调整排序后，按 **F5** 刷新文件夹顺序。普通文件夹可以跟随资源管理器排序，库、搜索结果和第三方文件管理器等场景可能按文件名排序。
- 图片超过完整解码预算时，部分静态 PNG 和 Windows 上的基线 JPEG 可以选择「加载缩小预览」。源文件上限为 128 MiB，预览长边最多 2048 像素，仅供查看。[内存实测](docs/performance-1.18.md)

## 编辑与打码

按 **E** 即可在当前窗口裁剪、拉直、调整尺寸、旋转或标注静态图片。裁剪支持预设和自定义宽高比，绘制箭头后可以拖动控制点调整位置。

![深色编辑界面，用文字和可调整的箭头标出山脊上的积雪](docs/images/readme-v1.19.0/zh-cn-editor.png)

按 **M** 后可用画笔或框选打码。「纯色」默认跟随主色，初始为黑色。点击「覆盖颜色」色块可单独选色，勾选「跟随主色」可恢复联动。马赛克、模糊和涂抹支持调整强度。保存打码图片时会去掉 EXIF 信息和内嵌缩略图。

![浅色编辑界面，用两个纯色矩形遮住虚构资料卡上的电话和邮箱](docs/images/readme-v1.19.0/zh-cn-redaction.png)

## 查看与复制动图

GIF、APNG 和动态 WebP 支持调速、暂停和逐帧查看。右键可选「复制动图原文件」或「复制当前帧」。**Ctrl+C** 默认复制 GIF 原文件，其他动图默认复制当前帧。复制原文件后，请保留源文件直到粘贴完成。暂停 GIF 后，点击播放条上的相机按钮可按原分辨率保存当前帧，默认文件名为 `原文件名-帧序号.png`，帧序号从 1 开始。请另选文件名以保护原动画。关窗时会等待导出完成。

![GIF 暂停在第 4 帧，共 48 帧，底部显示进度条、逐帧按钮和播放速度](docs/images/readme-v1.19.0/animation.png)

[截图来自 Windows 1.19.0 正式版](docs/images/README.md)，使用原创演示素材和虚构资料。

## 格式与设置

- 支持常见位图、SVG、JPEG XL、RAW 内嵌预览和 PSD 合并图。Windows 上的 HEIC、AVIF 等依赖系统解码扩展。WebM 无声播放需要 VP9 视频扩展，文件上限 64 MiB。
- 在「设置 → 常规」切换简体中文和英文。主题可选浅色、深色或跟随系统。切回其他窗口时会同步已保存的主题、强调色和语言。
- 在「设置 → 查看」中自定义背景颜色或让工具栏常驻。Windows 还支持打印和无边框看图。右键打开「窗口」菜单，可选择让窗口随图片缩放或保留窗口大小。
- 无边框浮窗的「留白不透明度」可调范围为 0%～100%。切到无边框模式后重启一次，即可启用透出桌面效果。最大化、全屏和编辑时使用实底。

## 下载与平台

- **Windows 10 / 11 x64** 是主要支持平台。[微软商店版](https://apps.microsoft.com/detail/9PCG7D394JFC)由微软签名，审核通过后自动更新。[GitHub Releases](https://github.com/Lianzy-Baimiao/LiteView/releases) 提供绿色版 ZIP 和无需管理员权限的当前用户安装包。
- **Linux x64、macOS Intel 和 Apple Silicon** 由 GitHub Actions 构建并运行单元测试，完整的桌面实机验证仍待完成。
- 每次发布都附有 SHA-256 校验清单和第三方许可。GitHub 上的包未签名，macOS 包未经公证。首次启动注意事项见[安装说明](docs/INSTALL.md)。

## 快捷键

| 操作 | 快捷键 |
|---|---|
| 打开 / 粘贴 | Ctrl+O / Ctrl+V |
| 上一张 / 下一张 | ← / →（按住连续翻），或鼠标侧键 1 / 2 |
| 切换滚轮缩放和翻图 | 鼠标中键 |
| 刷新文件夹顺序 | F5 |
| 适应窗口 / 原始大小 | Ctrl+0 / Ctrl+1 |
| 全屏 / 无边框（Windows） | F11 / Ctrl+B |
| 编辑 / 打码 | E / M |
| 复制 / 保存 | Ctrl+C / Ctrl+S |
| 打印（Windows） | Ctrl+P |
| 动图播放暂停 / 前后帧 | Space / , / . |
| 图片信息 / 关闭窗口 | I / Esc 或 Ctrl+W（双击关闭可在设置里选） |

表中列出默认按键。在「设置 → 快捷键」里可以分别修改查看和编辑快捷键。点击要修改的键位，再按键盘按键或鼠标左键、右键、中键、侧键，也可以搭配 Ctrl、Shift 或 Alt。鼠标快捷键在画布上生效。

## 从源码构建

请使用 Rust 1.95 或更新版本，推荐当前稳定版工具链。

- Windows 推荐 MSVC 工具链和 Visual Studio C++ Build Tools。GNU/MinGW 的本机路径配置见 [.cargo/config.example.toml](.cargo/config.example.toml)。
- 在 Ubuntu 上安装构建依赖。

```sh
sudo apt-get install libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
```

```sh
cargo test --locked --release --lib
cargo clippy --locked --release --all-targets -- -D warnings
cargo build --locked --release
```

发布与本地打包流程见 [RELEASING](docs/RELEASING.md)。

## 许可

[MIT](LICENSE)。第三方依赖和图标保留各自的许可，见 [第三方声明](THIRD-PARTY-NOTICES.md) 和发布包里生成的 LICENSES.html。

[隐私政策](docs/PRIVACY.md) · [更新日志](docs/CHANGELOG.md) · [待办事项](docs/TODO.md)
