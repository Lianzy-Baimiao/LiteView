# Issue #10 缩略图解码方案研究

> 实施更新（2026-12-06）：功能已按默认关闭的可选配置实现。此文保留前期研究；实际开销见 [实现与性能实测](ISSUE-10-PERFORMANCE.md)。

作者：lianzy
日期：2026-12-06（Asia/Shanghai）
代码基线：`2e86da4b918c45dfb781c14373153920225cc1bf`，v1.14.0。本文为源码和官方 API 研究，未实现新功能、未实测新增功能的耗时。

## 建议

采用独立的缩略图解码入口和有字节上限的内存缓存，只为可见条目及少量相邻条目生成静态缩略图。Windows 优先使用 WIC 的嵌入预览或解码时缩小；自带格式走受限的首帧解码或直接小尺寸栅格化。主图继续使用原有 Loader。

**不默认调用会生成磁盘缓存的 Shell 缩略图 API。** 项目 [PRD.md 第 32 行](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/docs/PRD.md#L32) 要求缩略图、预读只放内存；默认 Shell 提取会缓存结果，与当前约束不符。底部缩略图条本身已列在 [PRD.md 第 66 行](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/docs/PRD.md#L66) 的 P2 需求中。

## 已核实的代码事实

1. `Loader::Preview` 是按主画布尺寸制作的预览。`make_preview()` 根据画布和 DPI 计算大小，动画直接返回 `None`；`work()` 先调用完整的 `decode_file()`，再缩小。因此不能扩大 `preload()` 的列表来替代专门的小缩略图服务。[loader.rs:45](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/viewer/loader.rs#L45)、[loader.rs:142](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/viewer/loader.rs#L142)
2. `decode_file()` 将源文件完整读入内存。默认源文件上限 512 MiB、已知解码缓冲预算 4 GiB、动画帧缓存 256 MiB、静态图金字塔开启；这些默认值是主图能力设置，不适合作为缩略图任务的默认预算。[mod.rs:188](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/mod.rs#L188)、[mod.rs:254](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/mod.rs#L254)
3. 当前常见静态图解码为原尺寸 RGBA，再按需要生成金字塔；关闭 `pyramid` 只能免去金字塔，不会变成按目标尺寸解码。[raster.rs:12](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/raster.rs#L12)、[mod.rs:278](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/mod.rs#L278)
4. 当前 WIC 路径 `GetFrame(0)` → RGBA converter → 全尺寸 `CopyPixels`，没有 `GetThumbnail` 或 scaler。代码也明确说明 WIC codec 没有统一的分配器限额 API，尺寸预算不等于进程 RSS 硬上限。[wic.rs:44](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/wic.rs#L44)
5. GIF/APNG/WebP 的 `collect()` 默认会缓存多帧，超过预算后停止像素解码，并解析完整时间轴、保留源数据用于续播。设 `anim_cache=0` 仍会先取得第二帧，之后才判断超预算；不是专门的首帧模式。已有 `each_frame()` 支持回调返回 `false` 后立即停止，可供缩略图入口复用。[anim.rs:62](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/anim.rs#L62)、[anim.rs:95](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/anim.rs#L95)、[timing.rs:1](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/timing.rs#L1)
6. RAW 当前找最大内嵌 JPEG，再走普通 JPEG 完整解码；SVG 当前先以长边 2048 栅格化。缩略图分别适合选择足够清楚的小预览、直接按目标尺寸渲染，避免按主图路径绕一圈。[extra.rs:72](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/extra.rs#L72)、[extra.rs:171](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/extra.rs#L171)
7. Loader 已为主图优先、预读串行和过期结果丢弃设计了机制，应沿用这些原则。现有像素变换多处使用 Rayon，因此“同时一个缩略图任务”不能承诺“只用一个 CPU 核”。[loader.rs:108](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/viewer/loader.rs#L108)、[loader.rs:286](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/viewer/loader.rs#L286)、[raster.rs:123](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/src/decode/raster.rs#L123)

## Windows API 选择

| 方案 | 已核实行为 | 对本项目的判断 |
|---|---|---|
| WIC `GetThumbnail()` | 尝试取得帧内小预览；并非所有格式支持，JPEG/TIFF/WDP 可支持 | 作为快速分支，失败继续走其他分支；校验方向、尺寸、透明度 |
| WIC frame → scaler → converter | scaler 紧接支持的 frame 时可利用 codec 的原生缩放；原生缩放把转换合入解码，通常更省计算 | 适合 Windows 小缩略图入口；不能保证所有 codec 都避免完整解码 |
| `IThumbnailCache::GetThumbnail` | 已有系统缓存可以复用；提取结果默认会缓存，除非明确使用 `WTS_EXTRACTDONOTCACHE` | 不作为默认实现；避免引入磁盘缓存，且仍需处理系统 handler 的差异 |
| `IShellItemImageFactory::GetImage` | 默认取缩略图，无缩略图则返回图标；缺失时可能提取；`THUMBNAILONLY` 可禁用图标兜底 | 不作为本轮默认；`INCACHEONLY` 也可能读磁盘，`MEMORYONLY` 只适合已缓存图标，不能承诺内存缩略图快取 |
| 自带解码器首帧 + 缩小 | 能与项目支持的格式保持一致；普通位图的缩小前仍可能需要原尺寸像素 | 用于 WIC 不支持格式的受限兜底；不要生成金字塔或动画帧序列 |

Microsoft 官方来源（2026-12-06 已读取正文）：

- [IWICBitmapFrameDecode::GetThumbnail](https://learn.microsoft.com/en-us/windows/win32/api/wincodec/nf-wincodec-iwicbitmapframedecode-getthumbnail)
- [IWICBitmapSourceTransform](https://learn.microsoft.com/en-us/windows/win32/api/wincodec/nn-wincodec-iwicbitmapsourcetransform)
- [IThumbnailCache::GetThumbnail](https://learn.microsoft.com/en-us/windows/win32/api/thumbcache/nf-thumbcache-ithumbnailcache-getthumbnail)
- [IShellItemImageFactory::GetImage](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishellitemimagefactory-getimage)

以上系统调用和文件读取都应在后台进行。WIC 的较小输出缓冲区不是所有 codec 的内部工作内存保证；输入尺寸、文件大小检查和兜底预算仍然必要。Shell 提取耗时也没有适用于所有格式和机器的固定数值。

## 性能能够算清的部分

以下都是 **RGBA 像素容量计算，不是功能实测，也不是进程内存承诺**。公式为 `张数 × 实际像素宽 × 实际像素高 × 4`。

| 示例 | 单份 RGBA 容量 |
|---|---:|
| 160×120，12 张可见图片 | 0.879 MiB |
| 160×120，64 张缓存 | 4.688 MiB |
| 160×120 逻辑尺寸、200% DPI，64 张 320×240 图片 | 18.750 MiB |
| 160×120，10000 张全部保留 | 732.422 MiB |
| 6000×4000 主图 RGBA | 91.553 MiB |
| 6000×4000 主图加当前逐半金字塔 | 约 122 MiB |

如果同时保留 CPU 像素与 GPU 纹理，像素容量近似翻倍；上传暂存、队列、文件数据、解码器工作缓冲、驱动开销还要另算。只把缩略图缓存限制为 16 MiB 或 32 MiB，并不能将整个新增进程峰值限制在这个范围。

最需要防止的是缩略图生成阶段临时解码原图：24MP 图仅 RGBA 已约 91.6 MiB，多个并行任务会放大峰值；动画默认多帧缓存也会明显放大工作量。原生降采样、只取首帧、只启动一个低优先级后台任务和严格兜底检查，比缩略图绘制本身更决定性能。

## 实现边界与验证要求

- 显示条只请求可见范围及少量边缘预取；滚动时替换未开始任务，关闭或切目录时取消排队、丢弃过期结果。对正在执行且不可协作取消的 codec，不宣称瞬时中断。
- 单独使用字节 LRU；根据用户的轻量偏好，主报告已将推荐起点收紧为 96×72 逻辑像素、4 MiB 自管常驻像素预算，按需分配，CPU/GPU 副本一起计数。DPI 变化重算实际像素尺寸。缓存已解码的原图资源可立即复用时使用它，但不能为了小图触发主图完整解码。
- 首次展开渐进显示，主图请求及动图播放优先；禁止 UI 线程进行文件 IO、解码、重采样。任务完成才触发重绘，静止时不持续请求帧。
- 缩略图自解码不沿用主图 4 GiB 预算。对已知会超过缩略图工作预算的回退，保留占位；主图仍可点击打开。若要求所有超大格式均立即有小图，需要额外的流式/降采样支持与专门测试。
- 测试对照需记录关闭、首次展开、缓存命中、快速横滚、主图连续翻页、动图播放、100%/200% DPI、大目录和大图场景。分别采集 UI 帧时间 p95、主图打开/切换 p95、专用工作集/提交峰值、GPU 内存、磁盘读取量；用同一 release 构建、硬件和文件集比较。
- [PRD.md:458](https://github.com/Lianzy-Baimiao/LiteView/blob/2e86da4b918c45dfb781c14373153920225cc1bf/docs/PRD.md#L458) 的历史数据来自不同阶段开发机，可作为基线背景；不能据此宣称新缩略图条固定损耗 1%、5% 或若干毫秒。

研究结论：满足 issue 的可点击缩略图条值得做。96×72 实际像素每张 27 KiB，24 张单份仅 648 KiB，常规缓存不必设计为几十 MiB；新增峰值和首次生成耗时主要取决于解码路径。仅改 UI、扩大原有预读范围，会破坏现有低内存设计。采用按需加载、专门缩略图解码和有上限的内存缓存后，再用前述对照测试给出真实损耗。
