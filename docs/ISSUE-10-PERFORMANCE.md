# LiteView 文件夹缩略图条：实现与性能实测

作者：lianzy
测试日期：2026-12-06（Asia/Shanghai）
代码基线：main `2e86da4b918c45dfb781c14373153920225cc1bf`，版本 1.14.0。候选程序为本地测试构建。

## 功能与使用

多窗口模式与缩略图同时开启时，“常规”和“查看”设置页显示性能说明，工具栏缩略图按钮的悬停提示也显示该说明。启用第二项时显示一次轻提示；关闭任一项会移除性能提示。提示说明内存占用随窗口数增加，同时生成缩略图可能增加 CPU 负载，建议窗口较多时按需关闭。中文与英文均支持。

点击底部工具栏中信息按钮左侧的缩略图按钮即可开关，开启时按钮高亮；也可按 `Ctrl+,` 打开设置，在“查看”中勾选“底部显示同文件夹缩略图”。两处共用当前窗口的设置并立即保存。默认关闭，旧配置也保持关闭。鼠标移到底部显示，同目录至少有两张图片时生效；滚轮或拖动横向浏览，点击跳转。

缩略框为 96×72 逻辑像素，实际输出随 DPI 缩放，最高按 200%（192×144）生成。只排队可见项及两侧各两项；缓存最多 24 项，同时受 4 MiB 像素预算限制。上传后不持久保留 CPU 像素；隐藏取消排队、保留缓存，关闭开关清空缓存并停止工作线程。

单张 96×72 RGBA 为 27 KiB，24 张一份像素合计 648 KiB。200% 时单张 108 KiB、24 张合计 2.53 MiB。4 MiB 是缓存上限，不是预先分配量，也不是整个进程增量上限。

第一次需要解码时启动一个缩略图服务（协调线程和单线程 Rayon 池，共两条后台线程）；同一时间只解一张。主图加载和邻图预读有优先权。离开、切目录和文件变动使用失效代数拒收过期结果。

## 三轮实测结果

以下为每场景三次的中位数；完整最小/最大值在 `summary.json`。展开阶段统一观察 5 秒，包含首次解码和脚本触发的界面重绘；CPU 时间为整个进程的累积 CPU，不是墙钟时长。

| 样本 | 首批完成 ms | 再展开缓存命中 ms | 最终缓存 KiB / 项 | 首展专用工作集峰值增量 MiB | 缓存命中阶段专用工作集增量 MiB |
|---|---:|---:|---:|---:|---:|
| 12MP JPEG | 666.5 | 0.031 | 540 / 20 | +4.72 | +1.54 |
| 12MP PNG | 2583.5 | 0.024 | 324 / 12 | +99.54 | +2.54 |
| GIF 动画 | 360.8 | 0.020 | 384 / 16 | +3.86 | +3.18 |

首批完成包含 200ms 悬停防抖、等待主图空闲、可见项和边缘预取的完成时间；图片会逐张出现。缓存命中数值是内部请求完成时间，不是显示器呈现时延。三种样本的再次展开阶段均要求零重新解码。内存增量以同样的新版本关闭场景为参照；CPU 周期补充对照见下文。

本次 12MP PNG 首次展开的专用工作集峰值增量约 100 MiB，来自解码期间的临时内存；缓存命中阶段增量约 2.54 MiB。4 MiB 缓存预算不能限制这类临时峰值。

| 样本 | 场景 | 首图 ms | 首次展开 CPU ms / 5秒（粗粒度） | 首次展开专用工作集峰 MiB | 缓存命中阶段专用工作集 MiB | 静置单核 CPU %（粗粒度） |
|---|---|---:|---:|---:|---:|---:|
| 12MP JPEG | 原 main | 168 | 15.6 | 46.47 | 43.38 | 0.000 |
| 12MP JPEG | 新版本关闭 | 167 | 109.4 | 46.46 | 46.43 | 0.000 |
| 12MP JPEG | 启用未展开 | 157 | 531.2 | 44.12 | 36.28 | 0.000 |
| 12MP JPEG | 启用并展开 | 143 | 437.5 | 51.18 | 47.96 | 0.000 |
| 12MP PNG | 原 main | 224 | 562.5 | 44.31 | 44.21 | 0.000 |
| 12MP PNG | 新版本关闭 | 221 | 468.8 | 44.45 | 43.64 | 0.000 |
| 12MP PNG | 启用未展开 | 213 | 437.5 | 41.83 | 36.24 | 0.790 |
| 12MP PNG | 启用并展开 | 225 | 2515.6 | 143.99 | 46.18 | 0.000 |
| GIF 动画 | 原 main | 146 | 312.5 | 80.42 | 78.42 | 6.343 |
| GIF 动画 | 新版本关闭 | 138 | 281.2 | 80.16 | 79.02 | 7.066 |
| GIF 动画 | 启用未展开 | 125 | 15.6 | 77.24 | 76.04 | 8.636 |
| GIF 动画 | 启用并展开 | 135 | 640.6 | 84.02 | 82.20 | 8.703 |

“关闭”和“启用未展开”的全部运行均检查缩略图工作服务启动数、完成解码数和像素缓存为零。它们没有缩略图解码开销。进程指标存在波动；CPU 毫秒结果受下述计数量化影响，不用于判断功能增量，补充周期对照可供参考。不能由三次样本断言绝对零损耗。

静置在脚本结束后取 +500..+2500ms，排除关闭进程、写配置和写测试报告的开销。静态图与播放中的 GIF 分开看，GIF 自身仍需要重绘。

## CPU 周期补充对照

上述 CPU 毫秒计数在轻负载下出现明显量化波动，部分持续绘制窗口仍记为 0。因此另以同一个候选程序补做 18 次运行（三种样本×关闭/展开×三轮），通过 QueryProcessCycleTime 记录进程周期。以下以百万周期为单位；不把周期换算成毫秒，因为频率与调度状态会变化。

| 样本 | 首展关闭 Mcycles | 首展开启 Mcycles | 缓存命中关闭 Mcycles/秒 | 缓存命中开启 Mcycles/秒 | 隐藏静置关闭 / 开启 Mcycles/秒 |
|---|---:|---:|---:|---:|---:|
| 12MP JPEG | 922.9 | 1985.6 | 177.8 | 213.9 | 0.61 / 0.47 |
| 12MP PNG | 909.3 | 7602.7 | 188.9 | 223.6 | 0.57 / 0.50 |
| GIF 动画 | 1235.1 | 1461.3 | 245.6 | 268.2 | 207.70 / 197.71 |

首展与缓存命中阶段含脚本约每 16ms 请求一次重绘，故持续开销代表这个人为重绘负载，不能直接换成真实使用中的平均 CPU 百分比。静置阶段脚本已耗尽；GIF 仍播放。补充数据保存在 `tasks/measurement-cycles/`。

## 交互与帧开销

| 样本 | 缩略图点击到完成回放 ms | 关闭时 UI 更新 p95 µs | 缓存命中时 UI 更新 p95 µs |
|---|---:|---:|---:|
| 12MP JPEG | 42 | 164.2 | 217.3 |
| 12MP PNG | 42 | 198.3 | 210.5 |
| GIF 动画 | 42 | 410.6 | 482.0 |

点击测试从鼠标释放前的标记计到 `waitloaded` 完成后的标记，包含脚本步进/帧调度，是回放观察值；目标是已预读的相邻图，不能代表随机大图加载。每次都断言目标文件为 001 且状态为 shown。UI 更新只包含 App 逻辑，不含 GPU 绘制、呈现、帧限速或输入到光子的时延；原 main 没有此新增采样，所以这里只比较同一候选程序。

## 样本、环境与复现

- Windows：Microsoft Windows 11 专业版 26300；CPU：13th Gen Intel(R) Core(TM) i9-13900H，20 逻辑处理器；RAM 31.66 GiB。
- 显示环境：[1360, 768]，系统 DPI 96；应用客户区 1000×650。实际 GUI 测量为本机 DPI，未切换系统到 150%/200%。
- GPU/驱动记录见 `tasks/benchmark-hardware.json`；程序实际渲染器见各次 app.log。
- Rust：rustc 1.95.0 (59807616e 2026-04-14)；两份程序均使用仓库 `release`：opt-level=3、fat LTO、codegen-units=1、strip=true。
- Python 3.14.5、Pillow 12.2.0、psutil 7.2.2；生成样本固定随机种子，文件 SHA256 保存在 fixtures.json。
- 12MP JPEG：32 个文件，共 103.76 MiB。每张 4000×3000，合成纹理与编号。
- 12MP PNG：12 个文件，共 210.11 MiB。每张 4000×3000，合成纹理与编号。
- GIF 动画：16 个文件，共 0.46 MiB。每个 GIF 为 480×320、24 帧、40ms/帧，播放开启。

每个运行使用独立配置目录；四种场景按轮次轮换顺序。没有清空 OS 文件缓存，因此是文件缓存自然状态下的重复运行，不能称为冷盘测试。20ms 采样可能漏掉更短的内存波峰；CPU 时间在本机约有 15.625ms 量化粒度。读取字节是进程 I/O 计数，不能当作物理磁盘读取。没有测量 GPU 专用/共享显存，也未将其与进程提交量相加。

在 `source` 目录复现（输出目录必须不存在）：

```powershell
python packaging/measure_thumbnails.py --baseline ../tasks/artifacts/LiteView-main.exe --candidate ../tasks/artifacts/LiteView-thumbnails.exe --fixtures ../tasks/thumbnail-fixtures --out ../tasks/measurement-repeat --rounds 3 --cases jpeg png animation
# 补充同程序 CPU 周期对照：另用新输出目录
python packaging/measure_thumbnails.py --candidate ../tasks/artifacts/LiteView-thumbnails.exe --candidate-only --compare-feature-only --fixtures ../tasks/thumbnail-fixtures --out ../tasks/measurement-cycles-repeat --rounds 3 --cases jpeg png animation
```

程序校验：

| 程序 | 字节 | SHA256 |
|---|---:|---|
| main | 17207296 | `74dac6fa039ec8f05ae747440436ed071c477f130597b6b72f30895859ede176` |
| candidate | 17355776 | `7be7d9a3e5ccaa8a1cf994333477e407673209268a5ba949488783c19894b773` |

候选程序体积比 main 增加 145 KiB（0.86%）。

## 验证与限制

- `cargo test --release --locked --lib`：287 通过、0 失败、4 个原有忽略项。新增覆盖配置默认值与持久化、底部显示、点击与滚动、画布拖拽、矮窗口按钮避让、线程退出竞态、缓存预算与失效、静态首帧、透明像素、方向和格式限制。
- `cargo clippy --locked --release --all-targets -- -D warnings` 通过；最终 release 构建和 Windows 图标、版本、PerMonitorV2、长路径资源检查通过。
- Windows Python 辅助回归：21 项中 13 通过、8 项因未启用其专门的安装/私有桌面集成条件而跳过。36 次主对照回放和 18 次 CPU 周期补测全部通过，并检查了首轮截图。
- 本轮同时修复原 main 的动图 `Duration::div_f32` 纳秒精度回归，改用 div_f64；基线独立测试先复现 4 失败，修复后 5 项全部通过。另有三处等价写法调整使现有 Clippy 严格检查通过。
- 首版支持常见静态图片及 GIF/APNG/WebP 的合成首帧，Windows JPEG/HEIF/AVIF 使用 WIC 小图路径。RAW、PSD、JXL、HDR/EXR、视频以及超限或系统缺少解码器的文件显示可点击占位，仍可点击交给主查看器处理。
- 缩略图输入文件上限 64 MiB，已知解码缓冲预算 256 MiB；部分格式仍需临时解码完整像素，系统 codec 内部内存不受硬分配器限制。不可中断的单个解码可能在隐藏/关闭后继续短暂运行，其结果会被丢弃。
- 大目录只布局可见项，单元测试覆盖 100/1000/10000 项；本次磁盘性能样本分别为 32/12/16 个文件，不能外推为万图目录扫描速度。

原始证据位于 `tasks/measurement-final/`：`environment.json`、`results.json`、`summary.json`，以及每次运行的配置、replay.txt、app.log、samples.json、profile.json（候选程序）和首轮截图。本报告未把预跑数据纳入正式统计。

缩略图条截图保存在本地证据目录 `tasks/measurement-final/jpeg-candidate-on-expanded-0/first.png`，未随源码提交。

## 实测后的窗口位置修复

交付后发现，旧配置记录的窗口位置可能完全落在当前显示器外。已增加启动位置校正，并在最大化前校正普通窗口位置，避免点击还原后再次消失。原来的 main 基线也有这一缺陷。

本报告性能数据及上方 candidate 校验值仍对应原测量程序 `tasks/artifacts/LiteView-thumbnails.exe`；下列交付程序另含窗口位置修复，未重新运行前述 54 次性能对照。

- 当时交付版本（现保存在 `tasks/artifacts/LiteView-window-recovery.exe`）：17361408 字节，SHA256 `07fd0818ad44878b5541b895e5cad3230822a07a001f198ad78e65e5f8937f88`。
- 修复后 release 库测试：289 通过、0 失败、4 个原有忽略项；严格 Clippy 和 Windows 资源检查通过。
- 无图片参数、无开发脚本的真实启动验收：屏外无边框、屏外系统边框、负方向屏外、原有屏内位置、全新配置、最大化后还原，共六种场景通过；各场景的最小化恢复均通过。旧测量程序在四种屏外场景失败。
- 复现与结果：`packaging/windows_visibility_probe.py`、`tasks/window-startup-baseline-final/`、`tasks/window-startup-fixed/`。本次 GUI 验证仍为本机 96 DPI。

## 发布前本地验收：双功能性能提示（2026-12-06）

当时交付至 E:/AI分析/LiteView/dist/LiteView.exe，17366016 字节，SHA256 9e4562fd33457d275ce3b5c6bc05b58cf901b246ca7c2410c8a1a5ed43d09d69。此为版本提升前的本地测试程序，正式 v1.15.0 以 GitHub Release 附件和校验清单为准。

本版新增多窗口与缩略图同时开启时的设置页说明、工具栏悬停说明及启用时轻提示，关闭任一项时移除性能提示。release 库测试 293 通过、0 失败、4 个原有忽略项；严格 Clippy、构建和 Windows 资源检查通过。真实窗口已检查中文、英文及窄窗显示，六种普通启动场景通过。GUI 回放二进制与交付文件 SHA256 一致。

证据：tasks/performance-tip-tests.log、tasks/performance-tip-clippy.log、tasks/performance-tip-build.log、tasks/performance-tip-resources.log、tasks/performance-tip-gui-final/、tasks/performance-tip-startup/、tasks/performance-tip-delivery.json。本次只增加 UI 提示，未重新运行单窗口或多窗口性能基准。

## 工具栏开关版本验收（历史记录，2026-12-06）

以下为上一版交付记录，该程序现保存在 tasks/artifacts/LiteView-toolbar.exe。

`E:/AI分析/LiteView/dist/LiteView.exe` 已更新为包含窗口位置修复和工具栏开关的版本，17363968 字节，SHA256 `55c9953b7c17e23b270102f2e9f0584b90c70b7eab863313fc9f27ba2ce697cb`。

- release 库测试 292 通过、0 失败、4 个原有忽略项；严格 Clippy、release 构建和 Windows 资源检查通过。
- 宽窄窗口真实回放确认按钮开关、高亮和运行中的设置保存；关闭后缓存字节、项目及待处理数量归零。外置工具栏截图确认按钮正常显示，其点击与设置联动由 egui 集成测试覆盖。
- 最终二进制通过六种无图片参数、无开发脚本的普通启动及最小化恢复检查。GUI 回放和交付程序的 SHA256 一致。
- 关闭时立即清空缓存并请求后台退出；已经执行的单个解码需要结束后退出，不能强行中断。设置保存不意味着其他已经打开的进程会立即同步开关。
- 证据：`tasks/toolbar-tests.log`、`tasks/toolbar-clippy.log`、`tasks/toolbar-build.log`、`tasks/toolbar-resources.log`、`tasks/toolbar-gui-final/`、`tasks/toolbar-startup-final/`、`tasks/toolbar-delivery.json`。

多窗口 21 组实测见 [多窗口资源报告](ISSUE-10-MULTIWINDOW.md)。该报告使用工具栏改动之前的窗口修复版；本节新版进行了功能和启动验证，未重跑此前 54 次单窗口性能对照或 21 组多窗口基准。
