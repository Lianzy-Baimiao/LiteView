# Issue #11：常用比例裁剪验收

作者：lianzy

日期：2026-12-07

## 本次修正

用户对首版提出三点反馈：进入编辑看不到比例功能；拖动会改变比例；缩小后切换比例仍以小框为基准。本轮按这些实际操作修正，基线仍为 main `23ab767`。

普通编辑的属性栏直接显示“原图比例、1:1、3:4、4:3、16:9、9:16、自由”，无需快捷键或展开菜单。点击任一比例即进入独立裁剪工具；窄窗自动换行。每次点击预设（含重复点击当前比例）都按当前整张图片重新生成居中的最大范围，不受此前小框面积或位置影响。

点击裁剪图标或 C 时默认保持原图比例。本次编辑选择的比例保存在 Editor 中，应用、取消、切换工具后再进入裁剪仍保留；显式选择“自由”才解除约束。四角调整固定对角位置，框内拖动平移，框外重新拖出区域也遵守选定比例。输出采用整像素边界，取整误差最多一像素；极小图像无法精确表达所有比例。

预览不复制或重采样图片。Enter 或“应用裁剪”提取原像素并记录一条可撤销历史；Esc 或“取消裁剪”放弃预览。拖动中第一次 Esc 恢复原框。保存、完成或复制退出会先应用当前框。普通选择工具的像素编辑和 Ctrl+Shift+X 裁剪到选区继续可用。

## 旧程序复现

`tasks/artifacts/LiteView-issue-11-first.exe` 保存首版候选，SHA-256 为 `e3bce799bbf9ae03d236d70decf34cd0f604f92518698a4c6348455b801e8fec`。

同一张 640×400 坐标编码图片的隔离窗口回放结果：

| 操作 | 首版实际结果 | 用户预期 |
| --- | --- | --- |
| C 进入裁剪后不等距拖动右下角 | 500×298，比例改变 | 保持原图 8:5 |
| 16:9 缩小后改成 1:1 | 330×330 | 从整图生成 400×400 |
| 16:9 缩小后重选 16:9 | 440×247 | 从整图生成 640×360 |

失败结果与截图保存在 `../../tasks/issue-11-feedback-red/`。首版 311 项测试曾通过，但大部分先按 C 并直接注入比例状态，未覆盖普通编辑入口、默认比例和重选预设。本轮将比例选择改为实际按钮点击，按用户操作补充回归。

## 修正版验收

完整 release 库测试 313 通过、0 失败、4 个原有忽略项，严格 Clippy 所有 target 通过。当前裁剪相关新增测试共 20 项：6 项几何、14 项编辑器交互。编辑器测试通过实际按钮选择比例，覆盖默认原图、再次进入裁剪、固定比例四角非等距拖动、框外重新框选、缩小后切换或重选比例、320/420/1000px 控件可见性、保存像素和历史。

首轮测试仅菜单隔离测试点击了分隔线，已将坐标修正为旋转菜单中心，并让各个按键从独立状态开始；重跑全套通过。首轮日志保存为 `../../tasks/issue-11-feedback-tests-first.log`，最终测试为 `../../tasks/issue-11-feedback-tests.log`，静态检查为 `../../tasks/issue-11-feedback-clippy.log`。

最终 release 构建与 Windows 资源检查通过。中英文真实窗口完成四种回放，确认拖动过程中预览框确实缩小且保持比例；保存输出逐像素等于原图对应区域：

| 场景 | 修正版保存结果 | 结果 |
| --- | --- | --- |
| 默认裁剪后不等距拖动 | 500×312 | 保持原图 8:5，整数取整误差小于 1px |
| 中文宽窗缩小后切换 1:1 | 原图 (120,0) 起，400×400 | 按整图恢复最大范围 |
| 中文宽窗缩小后重选 16:9 | 原图 (0,20) 起，640×360 | 按整图恢复最大范围 |
| 英文 440px 窄窗缩小后切换 1:1 | 原图 (120,0) 起，400×400 | 同样通过 |

最终回放证据为 `../../tasks/issue-11-feedback-gui-final/results.json`。截图识别裁剪框的四角，验证缩小动作实际发生；窗口边缘的半个控制点按截断边界识别。源码和交付程序未因截图识别逻辑调整而改变。

真实中文窗口另完成 1000→320→1000px 连续缩放及裁剪进入/取消，七个比例在 320px 自动换行且完整可见，应用/取消控件可见，返回宽窗恢复原布局；图片像素不变。证据为 `../../tasks/issue-11-feedback-layout/`。六种无脚本普通启动和最小化恢复全部通过，结果为 `../../tasks/issue-11-feedback-startup/results.json`。

## 验证边界

实际窗口在本机 Windows、96 DPI 运行；150% / 200% DPI 由 egui 事件测试覆盖。保存结果逐像素与原图对应区域比较，以验证没有拉伸或重采样。脚本使用临时图片、独立配置与程序自己的事件回放，不发送全局鼠标键盘输入。窄窗顶部原有工具栏颜色块与取消按钮重叠属于基线已有问题。

上述本地候选路径为 `../../dist/LiteView-issue-11.exe`，SHA-256 为 `ed08a6a4d49e3fc803bcf8b25632cfbbf9985a3937ce24d3c172120674b2b0fe`，与实际窗口回放程序一致。交付回执为 `../../tasks/issue-11-feedback-delivery.json`。候选验收阶段版本号沿用 1.15.2，当时未发布、评论或关闭 GitHub Issue，普通发布程序保留原版本。用户验收后已授权发布 v1.16.0 / 商店 1.16.0.0，正式发布产物另行记录，不以候选哈希冒充官方包。

## 正式发布验收（2026-12-07）

用户验收后发布 v1.16.0，提交及标签指向 `a9569d23aef9cf0eeb6b8090de1cb4d64a021f88`。提升版本后重新完成本地发布门禁：313 项 release 库测试通过、4 项原有忽略，严格 Clippy、release 构建、Windows 资源和许可证清单通过；Python 打包测试 35 通过、8 跳过，绿色版打包成功。

[三平台 CI](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/47800943785)全部成功后推送标签，[正式 Release](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/47802928962)的 Windows x64、Linux x64、macOS arm64/x64、许可证和发布任务全部成功。Windows 安装包和 MSIX 生命周期门禁通过；[v1.16.0](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.16.0)于北京时间 19:00:14 发布。

下载后核对所有公开附件大小、GitHub digest、SHA256SUMS，核对商店 MSIX 的身份、1.16.0.0 版本、x64 架构及不含测试签名。官方 EXE 的 SHA-256 为 `c84f35e98d5336d4667f7b7848309bf3e0c730548696a5f8e8e3ccca512a6e4d`，与商店包内 EXE 完全相同；MSIX SHA-256 为 `7a612e505600e7fb5d24f90ab67e752b6598a33965d3d356e81d79d0c82021e1`。证据为忽略目录 `../dist/release-1.16.0/verified-artifacts.json`。

使用下载的官方 EXE 再次完成上述四种裁剪回放，结果依次为 500×312、400×400、640×360、400×400，保存像素均等于原图对应区域；六种普通启动及最小化恢复全部通过。结果为 `../../tasks/release-1.16-official-crop/results.json` 和 `../../tasks/release-1.16-official-startup/results.json`，与官方 EXE 哈希绑定。本机正式程序已更新为该文件，旧程序备份保留。

微软商店 Submission 22（`1152921505702623453`）已上传并验证 1.16.0.0，保存中英文新增功能后提交认证；回执显示预处理第 2/4 步，认证通过后自动发布，不代表已经上架。详见[商店提交记录](STORE-LISTING.md)。[Issue #11 的发布回复](https://github.com/Lianzy-Baimiao/LiteView/issues/11#issuecomment-7480175436)已核对正文，Issue 以 completed 关闭。

## 复验命令

在 source 目录把 Rust 工具链加入 PATH，并设置 `RUSTFLAGS=-C target-feature=+crt-static`：

```powershell
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release --lib
cargo build --locked --release
./packaging/test_windows_resources.ps1 -Binary target/release/LiteView.exe
python ../tasks/verify_crop_feedback.py --binary target/release/LiteView.exe --out ../tasks/issue-11-feedback-rerun
python ../tasks/verify_crop_layout.py --binary target/release/LiteView.exe --out ../tasks/issue-11-feedback-layout-rerun
python packaging/windows_visibility_probe.py --binary target/release/LiteView.exe --out ../tasks/issue-11-feedback-startup-rerun
```

输出目录须为尚不存在的新目录。使用旧候选验证失败时加 `--layout dropdown`，以适配首版下拉入口；修正版默认通过编辑入口直接点击可见比例。
