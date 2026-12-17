# LiteView v1.20.0 — 快速旋转与照片拉直

作者：lianzy

## 本版更新

- **看图时快速旋转**。单击底部旋转按钮可顺时针旋转 90°。点击旁边的下拉箭头，可选顺时针 90°、逆时针 90°、180°，或选择「拉直照片…」直接进入裁剪预览。
- **照片拉直范围扩大到 ±45°**。滑杆中间适合微调地平线，两端可快速调整大角度。点击「−1°」「+1°」每次调整一度，也可直接输入角度，精确到 0.1°。
- **预览后再保存**。默认自动裁去空白边缘。角度越大，裁去的画面通常越多。可在预览中重置角度，满意后按 Enter 应用，再按 Ctrl+S 保存。

感谢 [@hjiri27](https://github.com/Lianzy-Baimiao/LiteView/issues/12#issuecomment-7794066278) 对照片微调入口的建议。

## 下载与运行

- Windows 10 / 11 x64：`windows-x64.zip` 为绿色版，解压后运行 `LiteView.exe`；`windows-x64-setup.exe` 为当前用户安装包，不需要管理员权限。也可从 [Microsoft Store](https://apps.microsoft.com/detail/9PCG7D394JFC) 安装，商店更新需微软审核后推送。
- Linux x64：解压 `linux-x64.tar.gz` 后运行 `./LiteView`，构建基线为 Ubuntu 22.04。
- macOS：按机器选择 `macos-arm64.tar.gz`（Apple Silicon）或 `macos-x64.tar.gz`（Intel），将 `LiteView.app` 拖入 Applications。
- 发布包附 `SHA256SUMS.txt`、安装说明和第三方许可证。绿色版通过 `LiteView.portable` 标记将配置保存在程序旁的 `config` 目录。GitHub Windows 包没有代码签名，macOS 包没有公证。

## 已知限制

- 缩小预览适用于源文件不超过 128 MiB 的部分静态 PNG 和 Windows 基线 JPEG，长边最多 2048 像素，仅供查看。100% 查看、首次落笔、保存、复制和打印大图仍可能需要完整像素。多个窗口各有独立缓存，峰值会叠加。
- Windows 透出桌面需要系统合成和以无边框模式启动。从普通窗口按 Ctrl+B 切换后需重开一次。最大化、全屏和编辑时使用实底，透明区域仍接收鼠标操作。外置工具栏仅支持 Windows 无边框窗口。
- 缩略图显示静态首帧。复制动图原文件后请保留源文件直到粘贴完成，查看时的旋转只影响复制当前帧。
- 跟随资源管理器排序适用于 Windows 上可定位到真实目录的窗口。库、搜索结果和第三方文件管理器等场景可能按文件名排序。除外观设置外，其他设置仍由各窗口分别管理。
- WebM 限 Windows，需系统 VP9 扩展，支持 64 MiB 以内的无声画面播放。HEIC、AVIF 等格式依赖系统解码扩展。
- 打印限 Windows。Microsoft Print to PDF 已实测，实体打印机的边距、份数和异常状态仍待验证。任务进入系统队列后由 Windows 管理。
- 较矮的窗口中菜单可能需要滚动。Linux 和 macOS 的设置仍在主窗口内显示，原生桌面操作尚待完整实机验证。
