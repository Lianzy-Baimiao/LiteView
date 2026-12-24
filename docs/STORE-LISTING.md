# LiteView 商店提交记录

作者：lianzy

状态：2026-10-18 已核实 LiteView **通过微软认证**，用户随后自行点击“立即发布”。2026-10-22 经用户同意，已从 Microsoft Store 实际安装 **1.0.0.0 / SignatureKind=Store**，确认本机所在市场已能交付；完成测试后已卸载。不重复送审或点击发布，不据此宣称所有市场搜索收录均已完成。IARC 正式证书/ID 仍待独立核对。2026-10-30：1.7.0.0 已上架，CN、US、JP、DE、GB 五个市场都能查到、能搜到，年龄分级已显示（见 1.7.0.0 一节）；IARC 证书编号仍要在 Partner Center 核对。

## 1.21.2.0 更新（2026-12-25 提交认证）

- 从[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/51608285216)的 `Store-submission-x64` 取得 `LiteView-store-1.21.2.0-x64.msix`，SHA-256 为 `846dc1a76c71b8a91455defac3680b0120214b68887f3a1ab05c141a0efe2065`。
- 核对了 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.21.2.0 / x64。包中没有测试签名，EXE 与同批 Windows 绿色版逐字节一致，SHA-256 为 `54dbd22dfa46653e88c1c70db8b9a1f9b2c2a89ebe501c74dd5ea49d35bd2984`。
- Submission 28（`1152921505702825891`）保存后只列出 1.21.2.0，状态为 `Validated`。中英文一览的更新说明已重新打开逐字核对，中文 192 个字符，英文 502 个字符。
- 仅选 Windows 10/11 Desktop，关闭逐步推出和强制更新。沿用原有 458 字符 `runFullTrust` 说明与认证后立即发布选项。
- 2026-12-25 提交认证后，[合作伙伴中心](https://partner.microsoft.com/zh-CN/dashboard/products/9PCG7D394JFC/overview)显示“正在认证更新 / 产品更新: 正在认证 (Submission 28)”，通过认证后自动发布。回执与各步截图保存在 `dist/store-1.21.2-submission/submission-receipt.json`。

## 1.19.0.0 更新（2026-12-17 提交认证）

- 从[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/49988993263)的 `Store-submission-x64` 取得 `LiteView-store-1.19.0.0-x64.msix`，SHA-256 为 `d9fdcf9185628dd17d30df82a4652b907b55170fb401006de8956c8984558745`。
- 核对了 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.19.0.0 / x64。包中没有测试签名，43 个图标与仓库一致。EXE 与同批 Windows 绿色版逐字节一致，SHA-256 为 `bf3f1ee6646c7179ee03f20c8fe79fc1a2a2d589301bb13a46319f0c8c40a879`。
- Submission 25（`1152921505702742469`）保存后只列出 1.19.0.0，状态为 `Validated`。中英文一览的更新说明已重新打开核对，中文 319 个字符，英文 1001 个字符。
- 仅选 Windows 10/11 Desktop，关闭逐步推出和强制更新。验证时提示 `runFullTrust` 需要审核。
- 北京时间 14:52，[合作伙伴中心](https://partner.microsoft.com/zh-cn/dashboard/products/9PCG7D394JFC/overview)显示“产品更新: 正在认证”，通过认证后自动发布。回执保存在 `dist/store-1.19.0-submission/submission-receipt.json`。

## 1.18.0.0 更新（2026-12-17 提交认证）

- 从[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/49843141807)的 `Store-submission-x64` 取得 `LiteView-store-1.18.0.0-x64.msix`，SHA-256 为 `7aad3860dd2186b45f22f5954fab8324421e14640d52de724035509920b2f2c1`。
- 核对了 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.18.0.0 / x64。包中没有测试签名。EXE 与同批 Windows 绿色版逐字节一致，SHA-256 为 `620a7ef856c2550138d9bebece451a0adee8189d76a7c3c0ed277cf37c8cd49c`。43 个商店图标与仓库资源一致。
- Submission 24（`1152921505702735030`）保存后只列出 1.18.0.0，状态为 `Validated`。重新打开中英文一览，确认“此版本的新增功能”与写入的 351 个中文字符和 1097 个英文字符一致。
- 仅选 Windows 10/11 Desktop，关闭逐步推出和强制更新。验证时提示桌面应用能力 `runFullTrust` 需要审核。
- 北京时间 00:40，[合作伙伴中心](https://partner.microsoft.com/zh-cn/dashboard/products/9PCG7D394JFC/overview)显示“产品更新: 正在认证”，通过认证后自动发布。回执保存在 `dist/store-1.18.0-submission/submission-receipt.json`。

## 1.17.0.0 更新（2026-12-16 提交认证）

- 从[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/49770663857)的 `Store-submission-x64` 取得 `LiteView-store-1.17.0.0-x64.msix`，SHA-256 为 `e736cc8fc4d812126b57e2efe5aa2ff5044109b40a34d7f2344f99c002dd0db8`。
- 已核对 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.17.0.0 / x64。包中没有测试签名，EXE 与同批 Windows 绿色版逐字节一致，SHA-256 为 `043526e91d238fefee0760a214258e7199b7283ca29392d6427a26a10e7b1017`。
- Submission 23（`1152921505702731458`）保存后仅列出 1.17.0.0。中英文“此版本的新增功能”分别为 201 和 580 个字符，重新打开后已逐字核对。两份说明都介绍了纯色框选、画笔、默认黑色、换色和单独记忆覆盖颜色。
- 仅选 Windows 10/11 Desktop，逐步推出和强制更新均关闭。包验证提示 `runFullTrust` 需要审核，沿用原有桌面应用能力说明。通过认证后自动发布。
- 北京时间 18:41 保存[合作伙伴中心](https://partner.microsoft.com/zh-CN/dashboard/products/9PCG7D394JFC/overview)回执时，提交已完成，预处理正在进行（第 2 步，共 4 步）。本地回执保存在 `dist/store-1.17.0-submission/submission-receipt.json`，发布包校验记录在 `dist/release-1.17.0/`。

## 1.16.0.0 更新（2026-12-07 提交认证，2026-12-16 核实已上架）

2026-12-16 创建下一次更新前，合作伙伴中心显示 Submission 22 已在商店提供，更新草稿继承了 1.16.0.0 包。

- 包：`LiteView-store-1.16.0.0-x64.msix`，SHA-256 `7a612e505600e7fb5d24f90ab67e752b6598a33965d3d356e81d79d0c82021e1`，来自[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/47802928962)的 `Store-submission-x64` artifact。四平台发布检查以及 Windows 安装包、MSIX 生命周期均已通过。
- 核验身份为 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.16.0.0 / x64，未包含测试签名。包内 EXE 与公开 Windows 绿色版完全一致，SHA-256 `c84f35e98d5336d4667f7b7848309bf3e0c730548696a5f8e8e3ccca512a6e4d`。全部公开附件的大小、GitHub digest 和 SHA256SUMS 已核对。
- Submission 22（`1152921505702623453`）已上传、保存新版，显示 `Validated`；旧 1.15.2.0 由后台在保存时从本次草稿移除。中英文“此版本的新增功能”分别 204 / 631 字符，保存后重新读取核对一致，说明直接展示比例、拖动锁定比例及按整图重设裁剪范围。
- 设备仍只选 Windows 10/11 Desktop，未开启逐步推出或强制更新。沿用既有 runFullTrust 说明和通过认证后立即发布设置；包验证出现既有受限能力审核提示，未阻止验证和提交。
- 2026-12-07 已提交认证，提交后 Partner Center 显示“正在认证更新”、Submission 22 正在预处理（第 2 步，共 4 步），并注明“产品在通过认证后立即开始发布”。北京时间 19:11 保存回执；这是成功送审记录，尚未核实 1.16.0.0 已通过认证或上架。
- 提交前已核实 Submission 21（1.15.2.0）上架。包与校验记录保存在忽略目录 `dist/release-1.16.0/`，送审回执为 `dist/store-1.16.0-submission/submission-receipt.json`。此提交已进入认证，不要重复上传、取消认证或重建 Submission 22。

## 1.15.2.0 更新（2026-12-06 提交认证，2026-12-07 核实已上架）

- 上架：2026-12-07 提交新版前，Partner Center 显示 Submission 21 已在 Microsoft Store 中，并提示“你的最新产品现已在 Microsoft Store 上架”。

- 包：`LiteView-store-1.15.2.0-x64.msix`，SHA-256 `80a36a1db243ca1fc0c0e0b20c4a27db3a5e423dadb5dfd43ff12a30d00044d8`，来自[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/47648294488)的 `Store-submission-x64` artifact。该次四平台构建及 Windows 安装包/MSIX 生命周期验证全部通过。
- 本地核验身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.15.2.0 / x64，未含测试签名。包内 EXE 与公开 Windows 绿色版相同，SHA-256 `544e3aaef40d3bddfbd5656ff1f63e61bef83492dead7173859164b19bf669df`。公开五个下载包的校验清单和 GitHub 附件摘要均已核对。
- Submission 21（`1152921505702613828`）的新包上传、保存后为 `Validated`，草稿仅保留 1.15.2.0。中英文新增功能已保存并重新读取逐字核对，说明可选缩略图、多窗口性能提示、窗口位置恢复和动图计时改进。
- 设备仍只选 Windows 10/11 Desktop，未开启逐步推出或强制更新；保留既有 runFullTrust 用途说明和通过认证后立即发布选项。上传时出现既有 runFullTrust 受限能力审核提示，未阻止包验证和提交。
- 北京时间 2026-12-06 20:52 提交后，Partner Center 显示“正在认证更新”、Submission 21 正在预处理（第 2 步，共 4 步），并注明“产品在通过认证后立即开始发布”。这是当时的成功送审回执；2026-12-07 已核实上架，见上方记录。
- 提交时 Submission 20（1.14.0.0）已在商店上架。包、公开附件、哈希记录和送审回执保存在忽略目录 `dist/release-1.15.2/` 与 `dist/store-1.15.2-submission/`。

## 1.14.0.0 更新（2026-12-02 提交认证，2026-12-06 核实已上架）

- 上架：2026-12-06 提交新版前，Partner Center 显示 Submission 20 已在 Microsoft Store 中，可查看当前已发布产品详情。

- 包：`LiteView-store-1.14.0.0-x64.msix`，SHA-256 `688603c6f351a83f2906a64d3b788c913928f8cc6cb55dadc2416429bfe87012`，取自[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/46828363762)的 `Store-submission-x64` artifact。身份为 `ice.LiteView` / 1.14.0.0 / x64，没有测试签名；包内 EXE 与公开 Windows 绿色版的 SHA-256 同为 `fcfbb6fa7270f176bece400434c9df1449d2add1663b6f842a069c91aa562cb8`。
- Submission 20（`1152921505702569950`）已保存并送审。保存后草稿只剩新版，状态为 `Validated`；旧包仅从本次提交移除。中英文新增功能保存后逐字读回核对一致（202 / 678 字符）。商店图标随新版 MSIX 同步为山景微调方案。
- 设备仍只选 Windows 10/11 Desktop，未开启逐步推出或强制更新。提交选项保留原有 runFullTrust 用途说明和“通过认证后立即发布”。
- 2026-12-02 提交当时，Partner Center 显示「正在认证更新」、Submission 20 正在预处理，以及「产品在通过认证后立即开始发布」。当时只确认送审；2026-12-06 已核实上架，见上方记录。
- 证据和包校验记录在忽略目录 `dist/store-1.14.0-submission/` 与 `dist/release-1.14.0/`。

## 1.13.0.0 更新（2026-11-30 提交认证，2026-12-02 核实已上架）

- 上架：2026-12-02 提交新版前，Partner Center 显示 Submission 19 已在商店上架，并提示“你的最新产品现已在 Microsoft Store 上架”。

- 包：`LiteView-store-1.13.0.0-x64.msix`，SHA-256 `23328139897bea5857018b4c2f8f311a72010d56e5a67d7f1ed0ae811b1c49f7`，取自[正式 Release 构建](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/46444577713)的 `Store-submission-x64` artifact。身份为 `ice.LiteView` / 1.13.0.0 / x64，没有测试签名；包内 EXE 与公开 Windows 绿色版的 SHA-256 同为 `2e6f1973def7f7fc7d0dd25ce3c4226c25bf642d6ceaf5a61823f35015233c42`。
- Submission 19（`1152921505702551731`）已保存并送审。保存后草稿只剩新版，状态为 `Validated`；旧包只从本次提交移除。中英文新增功能均已保存并逐字读回核对。目标仍为 Windows 10/11 Desktop，未开启逐步推出或强制更新。
- Partner Center 已显示「正在认证更新」「产品在通过认证后立即开始发布」。这是送审回执，不是已上架；无需重复提交。

## 1.12.0.0 更新（2026-11-19 提交认证，2026-11-30 核实已上架）

- 上架：2026-11-30 商店目录在 CN 和 US 均返回 `ice.LiteView_1.12.0.0_x64__rz8m2sa64m4em`，Partner Center 也显示 Submission 18 已在商店上架。

- 包：`LiteView-store-1.12.0.0-x64.msix`，SHA-256 `ca8bde62a7d7154c0d12b798b81e7b5d6618f6f74d33f6bb5cfc1b9dadb9cf87`，取自 [Release 运行 44461513071](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/44461513071)（标签 v1.12.0）的 `Store-submission-x64` artifact。该运行的四平台构建、Windows 安装包与 MSIX 生命周期检查全部通过。
- 本地核对：身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.12.0.0 / x64，没有测试签名。包内 EXE 的 SHA-256 是 `b83d07c110004d78e38354617d6ab96f35d436366d3d8530a98dc135ef7041cd`，与 [GitHub v1.12.0](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.12.0) 正式 Windows 绿色版完全相同；该 ZIP 的 SHA-256 `869ade2eb2707529f93f21b5c0d9308c5e6fc0a6d89ae3af718bdf3ef45f2a07` 已与公开 `SHA256SUMS.txt` 核对。
- 提交：Submission 18 **1152921505702446560** 的新包已上传、保存并显示 `Validated`，1.11.0.0 随保存从草稿中移除；设备仍只勾选 Windows 10/11 Desktop，未开启逐步推出或强制更新。中英文“此版本的新增功能”保存后重新打开逐字核对一致（179 / 634 字符）。
- 送审：提交选项沿用“通过认证后立即发布”和原有 runFullTrust 用途说明（458 字符）。2026-11-19 提交，后台显示**“正在认证更新”**、Submission 18 正在认证，并写明“产品在通过认证后立即开始发布”。此时商店仍为 Submission 17（1.11.0.0）；1.12.0.0 尚未核实通过认证或上架。
- 用保留登录的专用 Edge 配置在隐藏桌面上完成。证据保存在忽略目录 `dist/store-1.12.0-submission/`：各步截图、`submitted-state.txt`、两种语言的文案和核对脚本。本次已完成送审，不要重复上传、取消认证或重建 Submission 18。

## 1.11.0.0 更新（2026-11-14 提交认证，2026-11-19 核实已上架）

- 上架：2026-11-19 displaycatalog 在 CN、US 两个市场都返回 `ice.LiteView_1.11.0.0_x64__rz8m2sa64m4em`。

- 包：`LiteView-store-1.11.0.0-x64.msix`，SHA-256 `ea6c33fb39fd4a16a770280eb48f390ab045f5eeaf82cc893df8c100b8d81453`，取自 [Release 运行 43487138673](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/43487138673)（标签 v1.11.0）的 `Store-submission-x64` artifact。该运行的四平台构建、Windows 安装包与 MSIX 安装、真实包身份启动、升级、卸载检查全部通过。
- 本地核对：身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.11.0.0 / x64，没有测试签名。包内 EXE 的 SHA-256 是 `3d380248f19f8ef2cc449d80c042888a0d16a37823641bf8a7a0beb10cb136ac`，与 [GitHub v1.11.0](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.11.0) 正式 Windows 绿色版完全相同；该 ZIP 的 SHA-256 `19862e6cee990541e5f9d0980638af27ed47d273dde471761f0cfdec52db5ecc` 已与公开 `SHA256SUMS.txt` 核对。
- 提交：Submission 17 **1152921505702400119** 的新包已上传、保存并显示 `Validated`，1.10.1.0 随保存从草稿中移除；设备仍只勾选 Windows 10/11 Desktop，未开启逐步推出或强制更新。使用 Codex 内置浏览器接续这个草稿，补齐英文说明；中英文“此版本的新增功能”均重新打开逐字核对一致（143 / 497 字符）。
- 送审：提交选项沿用“通过认证后立即发布”和原有 runFullTrust 用途说明（458 字符）。北京时间 2026-11-14 04:35 提交，后台显示**“正在认证更新”**、Submission 17 正在认证，提交步骤完成、预处理进行中，并写明“产品在通过认证后立即开始发布”。此时商店仍为 Submission 16（1.10.1.0）；1.11.0.0 尚未核实通过认证或上架。
- 证据保存在忽略目录 `dist/store-1.11.0-submission/`：`SUBMISSION.md`、`submission-receipt.json`、`submitted.jpg`、`submitted-state.txt`、原有上传及保存截图、两种语言的文案和 `verified-artifacts.json`。本次已完成送审，不要重复上传、取消认证或重建 Submission 17。

## 1.10.1.0 更新（2026-11-09 提交认证，2026-11-14 核实已上架）

- 包：`LiteView-store-1.10.1.0-x64.msix`，SHA-256 `4d339360b0069e7baaf63fb7b94ded7d862beda41a0823438b633b8aa3efac98`，取自 [Release 运行 42522791310](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/42522791310)（标签 v1.10.1）的 `Store-submission-x64` artifact。该运行一次通过，Windows 安装包与 MSIX 安装、真实包身份启动、升级、卸载检查全部通过。
- 本地核对：身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.10.1.0 / x64，没有测试签名。包内 EXE 的 SHA-256 是 `16f3618ccfbdbf7612e6a5149970e62682252eb292ccdd9844a813a269950849`，与 [GitHub v1.10.1](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.10.1) 正式 Windows 绿色版完全相同；该 ZIP 的 SHA-256 `d84978220162e47f7ed673e6ff660dcb396f5523286053027854e9d0118afc34` 已与公开 `SHA256SUMS.txt` 核对。未签名 MSIX 只用于商店提交。
- 提交：临时 Edge 开在隐藏桌面上，屏幕上什么都没出现（会话不是管理员，直接以中完整性启动），Windows 账号自动登录 Partner Center。开始时 Submission 15（1.10.0.0）已上架，没有进行中的更新。新建 Submission 16 **1152921505702347883**：上传本包后显示 runFullTrust 受限能力警告（预期），保存后总览显示 `Validated`，1.10.0.0 随保存移除。设备仍只勾选 Windows 10/11 Desktop，未开启逐步推出或强制更新。
- 文案与送审：中英文“此版本的新增功能”改成 1.10.1 的三行修复（148 / 424 字符），保存后重新加载逐字一致；安装程序那一条没写（商店版不经安装程序登记关联）。说明、功能、关键词、截图都没改。提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符）。北京时间 2026-11-09 05:50 提交，总览显示**“正在认证更新”**、Submission 16 正在认证，并写着“产品在通过认证后立即开始发布”。此时商店仍为 Submission 15；本记录不表示 1.10.1.0 已通过审核或已上架。
- 证据在忽略目录 `dist/store-1.10.1-submission/` 里：`SUBMISSION.md`、`submission-receipt.json`、截图 `00-start.png` 到 `14-state.png`、两种语言的文案和 `verified-artifacts.json`。本次已完成送审，不要重复上传、取消认证或重建 Submission 16。
- 上架：2026-11-14 displaycatalog 在 CN、US、JP 三个市场都返回 `ice.LiteView_1.10.1.0_x64__rz8m2sa64m4em`。

## 1.10.0.0 更新（2026-11-08 提交认证，2026-11-09 核实已上架）

- 包：`LiteView-store-1.10.0.0-x64.msix`，SHA-256 `049727482b76cae39e23199db51de376ad7824519362aed614256c6fe4fce74e`，取自 [Release 运行 42428442511](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/42428442511)（标签 v1.10.0）的 `Store-submission-x64` artifact。该运行的 Windows 安装包与 MSIX 安装、真实包身份启动、升级、卸载检查全部通过；第一次运行时 macOS x64 下载 licenses artifact 遇到 GitHub 接口超时，只重跑了这一项和发布，Windows 产物没有重新构建。
- 本地核对：身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.10.0.0 / x64，没有测试签名。包内 EXE 的 SHA-256 是 `8e276d9c17267560ef0f46e0df99bb923b59b1c6921a300a5de9dd1ff50960f1`，与 [GitHub v1.10.0](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.10.0) 正式 Windows 绿色版完全相同；该 ZIP 的 SHA-256 `85f1000233da71eef3f0df0de662f029150593873588a411197684542287c3f6` 已与公开 `SHA256SUMS.txt` 核对。未签名 MSIX 只用于商店提交。
- 提交：临时 Edge 开在隐藏桌面上，屏幕上什么都没出现（这次会话不是管理员，直接以当前的中完整性启动，不经 `medium.ps1`），Windows 账号自动登录 Partner Center。开始时 Submission 14（1.9.1.0）已上架，没有进行中的更新。新建 Submission 15 **1152921505702343593**：上传本包后显示 runFullTrust 受限能力警告（预期），保存后总览显示 `Validated`，1.9.1.0 随保存移除。设备仍只勾选 Windows 10/11 Desktop，未开启逐步推出或强制更新。
- 文案与送审：中英文“此版本的新增功能”改成 1.10.0 跟随资源管理器排序的四行（211 / 613 字符），保存后重新加载逐字一致。说明、功能、关键词、截图都没改。提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符）。北京时间 2026-11-08 09:08 提交，总览显示**“正在认证更新”**、Submission 15 正在认证，并写着“产品在通过认证后立即开始发布”。此时商店仍为 Submission 14；本记录不表示 1.10.0.0 已通过审核或已上架。
- 证据在忽略目录 `dist/store-1.10.0-submission/` 里：`SUBMISSION.md`、`submission-receipt.json`、截图 `00-start.png` 到 `16-submitted.png`、两种语言的文案和 `verified-artifacts.json`。本次已完成送审，不要重复上传、取消认证或重建 Submission 15。
- 上架：2026-11-09 提交 1.10.1.0 前，displaycatalog 在 CN、US、JP 三个市场都返回 `ice.LiteView_1.10.0.0_x64__rz8m2sa64m4em`。

## 1.9.1.0 更新（2026-11-06 提交认证，2026-11-08 核实已上架）

- 包：`LiteView-store-1.9.1.0-x64.msix`，SHA-256 `e103e33b96bd74dfbc29fb537f47df66a1147b1fde5f74e4c06cb4d3ef94447a`，取自 [Release 运行 42183555737](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/42183555737)（标签 v1.9.1）的 `Store-submission-x64` artifact。该发布运行的 Windows GIF 剪贴板专项、安装包与 MSIX 安装、真实包身份启动、升级、卸载检查全部通过。
- 本地核对：身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.9.1.0 / x64，没有测试签名。包内 EXE 的 SHA-256 是 `cb55e28372913759d6a5b69228cca5f1e09d7612db13481eb919d331dc2e507e`，与 [GitHub v1.9.1](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.9.1) 正式 Windows 绿色版完全相同；该 ZIP 的 SHA-256 `ee6396692fcc743816b6e77cd203680cb17bdd8a4d6ac59aae595db87e24e1dd` 已与公开 `SHA256SUMS.txt` 核对。未签名 MSIX 只用于商店提交。
- 提交：使用 Codex 内置浏览器进入已登录的 Partner Center。开始时 Submission 13（1.9.0.0）已上架，没有进行中的更新。新建 Submission 14 **1152921505702331710**：上传本包并保存后显示 `Validated`，保留既有 runFullTrust 受限能力警告；1.9.0.0 随保存从草稿中移除。设备仍只勾选 Windows 10/11 Desktop，未开启逐步推出或强制更新。
- 文案与送审：中英文“此版本的新增功能”更新为 1.9.1 GIF 复制修复（161 / 464 字符），保存后重新打开逐字核对一致。提交选项沿用“通过认证后立即发布”和原有 runFullTrust 用途说明。北京时间 2026-11-06 18:11 提交，后台显示**“正在认证更新”**、Submission 14 正在认证，提交步骤完成、预处理进行中，并明确显示“产品在通过认证后立即开始发布”。此时商店仍为 Submission 13；本记录不表示 1.9.1.0 已通过审核或已上架。
- 证据保存于忽略目录 `dist/store-1.9.1-submission/`：`SUBMISSION.md`、`submission-receipt.json`、`submitted.jpg`、`submitted-state.txt`、提交前及发布选项截图、两种语言的文案和 `verified-artifacts.json`。本次已完成送审，不要重复上传、取消认证或重建 Submission 14。
- 上架：2026-11-08 提交 1.10.0.0 前，displaycatalog 在 CN、US、JP 三个市场都返回 `ice.LiteView_1.9.1.0_x64__rz8m2sa64m4em`。

## 1.9.0.0 更新（2026-11-05 提交认证，2026-11-06 核实已上架）

- 包：`LiteView-store-1.9.0.0-x64.msix`，SHA-256 `840097d1a6a60323002b8b5ed783afbd667b9832b03558de177f7b9ef90d2ebe`，取自 [Release 运行 41906036571](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/41906036571)（标签 v1.9.0）的 `Store-submission-x64` artifact。一次性 Windows runner 上，安装包和 MSIX 的安装、真实包身份启动、升级、卸载回归都通过，MSIX 的安装和升级回执都是 `1.9.0`。导入的 DLL 与 1.8.0.0 相同（20 个）。
- 本地核对：身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.9.0.0 / x64，没有测试签名。包内 EXE 的 SHA-256 是 `32bb9cb0435eeb57069e872ede11bbf376c12f87ee6fb64428b809e273b94f98`，与 [GitHub v1.9.0](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.9.0) 正式 Windows 绿色版里的相同。该 ZIP 的 SHA-256 `3e3d293695908ee0fb1209a4eacf4aac765daabae339a1f66cd0d9c94f6bf8c2` 已与公开的 `SHA256SUMS.txt` 核对。未签名的 MSIX 只用于商店提交，没有作为公开附件。
- 提交：用户授权的是「做完了，记得推送发版，包括微软商城」。用户正在唯一一块屏上玩游戏，所以临时 Edge 开在隐藏桌面上，屏幕上什么都没出现，Windows 账号自动登录了后台。开始时 Submission 12（1.8.0.0）已上架，没有进行中的提交。新建的是 Submission 13 **1152921505702317923**。上传本包并保存后显示 Validated，保留 runFullTrust 受限能力警告；1.8.0.0 随保存从提交中移除。设备仍只勾选 Windows 10/11 Desktop，没开逐步推出，也没设强制更新。
- 文案与送审：中英文“此版本的新增功能”改成 1.9.0 的六行（349 / 1050 字符），重新加载后逐字一致。说明、功能、关键词、截图都没改。提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符）。点击“提交进行认证”后，总览显示**“正在认证更新”**、Submission 13 正在认证，并写明“产品在通过认证后立即开始发布”。在认证通过之前，商店里仍是 Submission 12（1.8.0.0）。满意度调查没有填。这次的反馈是在对话里转述的，没有 GitHub issue 要回复。
- 证据在忽略目录 `dist/store-1.9.0-submission/` 里：`SUBMISSION.md`、`submission-receipt.json`、截图 `01-overview.png` 到 `16-submitted.png`，包校验结果 `verified-artifacts.json`、`verified-release.json`，以及回归日志 `lifecycle/`。本次送审已经完成，不要重复上传、取消认证或重建 Submission 13。
- 上架：2026-11-06 提交 1.9.1.0 前，Partner Center 总览确认 Submission 13 已在 Microsoft Store 中，当前产品包版本为 1.9.0.0。

## 1.8.0.0 更新（2026-11-02 提交认证，2026-11-04 核实已上架）

- 包：`LiteView-store-1.8.0.0-x64.msix`，SHA-256 `8ff7366351cd59ac073021fab126f8079cd9d4e47946387041848d156b0cea50`；来自 [Release 运行 41459994311](https://github.com/Lianzy-Baimiao/LiteView/actions/runs/41459994311)（标签 v1.8.0）的 `Store-submission-x64` artifact。一次性 Windows runner 的安装包和 MSIX 安装、真实包身份启动、升级、卸载回归均通过；下载后的安装与升级回执均为 `1.8.0`。
- 本地核对身份为 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.8.0.0 / x64；候选没有测试签名。包内 EXE SHA-256 `ba25d568900ba31d85328f6d3bbf05f2348e1c983116e24967bdfa27c7bd17a3`，与 [GitHub v1.8.0](https://github.com/Lianzy-Baimiao/LiteView/releases/tag/v1.8.0) 正式 Windows 绿色版完全相同；该 ZIP 的 SHA-256 `cd9a5dbd6a651bd8044f7b6098fef81349a4812b74ce324f8d9b12be604ccaee` 已与公开 `SHA256SUMS.txt` 核对。未签名 MSIX 只用于商店提交，没有作为 GitHub 公开下载附件。
- 提交：用户已授权微软商店发布；原生 Edge 控制因无法可靠识别当前 URL 而中止，随后按用户要求改用 Codex 内置浏览器，成功进入已登录的 [LiteView 后台](https://partner.microsoft.com/zh-CN/dashboard/products/9PCG7D394JFC/overview)。开始时 Submission 11（1.7.1.0）已上架，没有进行中的提交。新建 Submission 12 **1152921505702297856**：上传本包并保存，后台显示 `Validated`；1.7.1.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop，保留 runFullTrust 受限能力警告。
- 文案与送审：中英文“此版本的新增功能”更新为 1.8.0 拖窗功能（161 / 511 字符，重新加载后逐字核对一致）；说明、功能、关键词、截图未改。提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文。点击“提交进行认证”后总览显示**“正在认证更新”**、Submission 12 正在认证，流程为提交完成、预处理进行中，并明确显示“产品在通过认证后立即开始发布”。本记录不表示 1.8.0.0 已通过认证或已上架；商店当前仍为 Submission 11。满意度调查已关闭，未代填。
- 上架：2026-11-04 商店的商品目录接口（`displaycatalog.mp.microsoft.com`）在 CN、US、JP、DE、GB 五个市场都返回 `ice.LiteView_1.8.0.0_x64__rz8m2sa64m4em`。
- 证据保存于 `dist/store-1.8.0-submission/`（忽略目录）：`submitted.jpg`、`submitted-state.txt`、`submission-receipt.json`；包校验结果为 `verified-artifacts.json`、`verified-release.json`。本次提交完成，不应重复上传、取消认证或重建 Submission 12。

## 1.7.1.0 更新（2026-10-31 提交认证，2026-11-02 核实已上架）

- 包：`LiteView-store-1.7.1.0-x64.msix`，SHA-256 `26afb817963c75a10ecbc5fb209a1756004795ea4e910fa47c33e350ad8ff465`；来自 Release 运行 41111315274（标签 v1.7.1）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.7.1.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.7.1 绿色版里的相同（`6cea621…9df7`）。清单与 1.7.0.0 相同（没有 DisplayName）。
- 提交：2026-10-31 用户在自己电脑上试过修好的版本后说「可以了，没问题，发版本吧」。临时 Edge 窗口自动登录 Partner Center。开始时 Submission 10（1.7.0.0）已上架、没有进行中的提交。新建 Submission 11 **1152921505702280699**：上传本包（Validated，保留 runFullTrust 受限能力警告），1.7.0.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为 1.7.1 的三行，再用一行带过之前的更新（244 / 687 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符）；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 10（1.7.0.0）。本版没有对应的 GitHub issue 要回复。截图在忽略目录 `dist/store-1.7.1-submission/`。

## 1.7.0.0 更新（2026-10-30 提交认证，2026-10-30 核实已上架）

- 包：`LiteView-store-1.7.0.0-x64.msix`，SHA-256 `a6c53d123dc0345a5c92cd924906ca623b17d20c7e54bbc8adacfe19df5c9eab`；来自 Release 运行 41010310435（标签 v1.7.0）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.7.0.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.7.0 绿色版里的相同（`671a5d0…c46a`）。清单新增 `.webm` 文件类型（共 31 个）；导入表里没有 mfplat.dll（运行时从 System32 加载，CI 的系统导入检查通过）。
- 提交：2026-10-30 用户在两块屏上调好缩放后说「调整完了，测试吧，测试完没问题就自己走全部发布流程」；真鼠标、真键盘测试通过后发布，沿用核实 1.6.1.0 上架时开着的临时 Edge 窗口（已登录 Partner Center）。开始时 Submission 9（1.6.1.0）已上架、没有进行中的提交。新建 Submission 10 **1152921505702275024**：上传本包（Validated，保留 runFullTrust 受限能力警告），1.6.1.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为 1.7.0 的五行，再用一行带过之前的更新（337 / 925 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符）；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 9（1.6.1.0）。本版没有对应的 GitHub issue 要回复。截图在忽略目录 `dist/store-1.7.0-submission/`。
- 上架：同日用户告知审核已通过。商店的商品目录接口（`displaycatalog.mp.microsoft.com`）在 CN、US、JP、DE、GB 五个市场都返回 `ice.LiteView_1.7.0.0_x64__rz8m2sa64m4em`；商店搜索「LiteView」在中文、英文环境下都能找到；各市场的年龄分级为 IARC 3+、ESRB E、PEGI 3、USK 0 等。

## 1.6.1.0 更新（2026-10-29 提交认证，2026-10-30 核实已上架）

- 包：`LiteView-store-1.6.1.0-x64.msix`，SHA-256 `f108f8d8de8731d6112f47b9db432147ea745b2f8b2068cf470a3df5fbb696f3`；来自 Release 运行 40844134169（标签 v1.6.1）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.6.1.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.6.1 绿色版里的相同（`109ff36…4cd2`）。
- 提交：2026-10-29 用户确认 1.6.0.0 已上架后说「发吧」，临时 Edge 窗口自动登录 Partner Center。开始时 Submission 8（1.6.0.0）已上架、没有进行中的提交。新建 Submission 9 **1152921505702265370**：上传本包（Validated，保留 runFullTrust 受限能力警告），1.6.0.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为 1.6.1 的内存与解码速度一项，再用一行带过之前的更新（292 / 771 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符）；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 8（1.6.0.0）。本版没有对应的 GitHub issue 要回复。截图在忽略目录 `dist/store-1.6.1-submission/`。

## 1.6.0.0 更新（2026-10-29 提交认证，2026-10-29 核实已上架）

- 包：`LiteView-store-1.6.0.0-x64.msix`，SHA-256 `f590431e74ab1d442268af96da91911b7733662683afe82e1ed899ef561ec6f2`；来自 Release 运行 40803817750（标签 v1.6.0）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.6.0.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.6.0 绿色版里的相同（`a76a3f4…47dd`）。
- 提交：2026-10-29 用户说「直接提交发包，包括微软商店」，临时 Edge 窗口自动登录 Partner Center。开始时 Submission 7（1.5.1.0）已上架、没有进行中的提交。新建 Submission 8 **1152921505702261966**：上传本包（Validated，保留 runFullTrust 受限能力警告），1.5.1.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为 1.6.0 的四项，再用一行带过之前的更新（316 / 853 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符）；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 7（1.5.1.0）。本版没有对应的 GitHub issue 要回复。截图在忽略目录 `dist/store-1.6.0-submission/`。

## 1.5.1.0 更新（2026-10-28 提交认证，2026-10-29 核实已上架）

- 包：`LiteView-store-1.5.1.0-x64.msix`，SHA-256 `2114b388d454eb26759b816f02e0d5d919c9871a372401c05966085b33e4bfca`；来自 Release 运行 40672119635（标签 v1.5.1）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.5.1.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.5.1 绿色版里的相同（`da06698…58c6`）。文件关联去掉了 DisplayName（资源管理器按扩展名显示类型），Name 仍是 `liteviewimages`。
- 提交：2026-10-28 用户说「发吧」后发布 v1.5.1 并更新商店，临时 Edge 窗口自动登录 Partner Center。开始时 Submission 6（1.5.0.0）已上架、没有进行中的提交。新建 Submission 7 **1152921505702254438**：上传本包（Validated，保留 runFullTrust 受限能力警告），1.5.0.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为 1.5.1 的三项，再用一行带过之前的更新（313 / 833 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用原文（458 字符；打开页面后过几秒才加载出来）；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 6（1.5.0.0）。本版没有对应的 GitHub issue 要回复。截图在忽略目录 `dist/store-1.5.1-submission/`。

## 1.5.0.0 更新（2026-10-28 提交认证，2026-10-28 核实已上架）

- 包：`LiteView-store-1.5.0.0-x64.msix`，SHA-256 `ad6b364f15a9c71f28195f5e50521ee79fbbc29d5d0b609afb1be7f4187c50cc`；来自 Release 运行 40555876411（标签 v1.5.0）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.5.0.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.5.0 绿色版里的相同（`4fe5117…2011`）。
- 提交：2026-10-28 用户授权推送发布并更新商店，临时 Edge 窗口自动登录 Partner Center。开始时 Submission 5（1.4.0.0）已上架、没有进行中的提交。新建 Submission 6 **1152921505702248285**：上传本包（概览显示 Validated，保留 runFullTrust 受限能力警告），1.4.0.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为 1.5.0 的三项，再用一行带过之前的更新（264 / 871 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明自动沿用原文；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 5（1.4.0.0）。本版没有对应的 GitHub issue 要回复。截图在忽略目录 `dist/store-1.5.0-submission/`。

## 1.4.0.0 更新（2026-10-27 提交认证，2026-10-28 核实已上架）

- 包：`LiteView-store-1.4.0.0-x64.msix`，SHA-256 `f66c1c1f74e9e52087f81bb9f26aae174cf4beb585d25ade2415af6712418de6`；来自 Release 运行 40368155921（标签 v1.4.0）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.4.0.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.4.0 绿色版里的相同（`42c0946…ef7e`）。
- 提交：2026-10-27 用户授权提交并更新商店，临时 Edge 窗口自动登录 Partner Center。开始时 Submission 4（1.3.1.0）已上架、没有进行中的提交。新建 Submission 5 **1152921505702236909**：上传本包（概览显示 Validated，保留 runFullTrust 受限能力警告），1.3.1.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为 1.4.0 的五项，再用一行带过之前的更新（300 / 888 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明自动沿用原文；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 4（1.3.1.0）。同日回复 GitHub #3。截图在忽略目录 `dist/store-1.4.0-submission/`。

## 1.3.1.0 更新（2026-10-26 提交认证，已上架）

- 包：`LiteView-store-1.3.1.0-x64.msix`，SHA-256 `8b28cc706b4a2826a3c9d7da77d2f9f7eeb439fee7c85fe1b9588ac26d8b39c9`；来自 Release 运行 40259222552（标签 v1.3.1）的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.3.1.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.3.1 绿色版里的相同（`419543e…281d`）。
- 提交：2026-10-26 用户授权自行提交，临时 Edge 窗口自动登录 Partner Center。开始时 Submission 3（1.3.0.0）已上架、没有进行中的提交。新建 Submission 4 **1152921505702229955**：上传本包（概览显示 Validated，保留 runFullTrust 受限能力警告），1.3.0.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”在 1.3.0 原文前加一行本版修复（394 / 1291 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明自动沿用原文；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 3（1.3.0.0）。满意度调查未代填。截图在忽略目录 `dist/store-1.3.1-submission/`。

## 1.3.0.0 更新（2026-10-24 提交认证，已上架）

- 包：`LiteView-store-1.3.0.0-x64.msix`，SHA-256 `e02ce2e586193ff11a8f5fae2c303f9fa63ea1e4298a9dd09416cf9b88ed747e`；来自 Release 运行 40040534755 的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.3.0.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.3.0 相同（`b29f9c6…481c`）。
- 提交：2026-10-24 用户在临时 Edge 窗口登录 Partner Center 后授权执行。开始时 Submission 2（1.1.0.0）已上架、没有进行中的提交。新建 Submission 3 **1152921505702218467**：上传本包（Validated，保留 runFullTrust 受限能力警告），1.1.0.0 随保存从提交中移除，设备仍只勾选 Windows 10/11 Desktop；中英文“此版本的新增功能”改为涵盖 1.2.0 与 1.3.0（294 / 928 字符，重新加载后逐字一致；说明、功能、关键词、截图未改）；提交选项沿用“通过认证后立即发布”，runFullTrust 用途说明沿用 1.0.0 原文；点击“提交进行认证”后总览显示“正在认证更新”。商店在认证通过前仍为 Submission 2（1.1.0.0）。1.2.0.0 没有上传，由本包取代。截图在忽略目录 `dist/store-1.3.0-submission/`。

## 1.2.0.0 更新（2026-10-23，未上传，由 1.3.0.0 取代）

- 包：`LiteView-store-1.2.0.0-x64.msix`，SHA-256 `32ae4cf90b93f2cc992982f11f4cd987e44871b8116cfc820e65c3014a889e1a`；来自 Release 运行 40017626731 的 `Store-submission-x64` artifact（一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.2.0.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.2.0 相同（`c541abe…5c4f`）。
- 状态：GitHub v1.2.0 已发布为 Latest。本记录写入时**尚未上传或送审**。Partner Center 同一时间只能有一个进行中的提交：上传前先确认 1.1.0.0（Submission 2）已认证发布或已结束。

## 1.1.0.0 更新（2026-10-22 提交认证，已上架）

- 包：`LiteView-store-1.1.0.0-x64.msix`，SHA-256 `bfc57c4b63a3d700b888ce69b7c2aed647e19f74663d431366ad6e9be63a8037`；来自 Release 运行 39815282764 的 `Store-submission-x64` artifact（MakePri / MakeAppx 通过，一次性 runner 的 MSIX 安装、启动、升级、卸载回归通过）。身份 `ice.LiteView` / `CN=56079E3F-5861-4D9C-B9C3-93F76224C42E` / 1.1.0.0 / x64，未签名（由商店签名）。包内 EXE 与 GitHub v1.1.0 相同（`6037536…75c3`）。
- 提交：2026-10-22 用户登录 Partner Center 并上传本包（Submission 2 **1152921505702205787**，包页面仅 1.1.0.0、Validated，设备仍只勾选 Windows 10/11 Desktop，保留 runFullTrust 受限能力警告）。随后按用户授权填写中英文“此版本的新增功能”（215 / 610 字符，重新加载后逐字一致；说明、功能、关键词未改），提交选项改为**通过认证后立即发布**，runFullTrust 用途说明沿用 1.0.0 原文，并点击“提交进行认证”。总览显示“正在认证更新”，商店当前仍为 Submission 1（1.0.0.0），认证通过后才会推送 1.1.0.0。满意度调查未代填。截图在忽略目录 `dist/store-1.1.0-submission/`。

## 实际交付（2026-10-22）

- `winget install --id 9PCG7D394JFC --source msstore` 成功安装包族 `ice.LiteView_rz8m2sa64m4em`，版本 1.0.0.0，签名类型 Store。
- 商店安装后的 EXE SHA256 为 `21ddc58f7d9d9e3d5589566e725fce1fc209288bfe82018adaaac6eaf058ac6a`，与 GitHub 公开版相同。
- 该次真实包身份和 ProgID 文件激活测试发生在 **25H2 / 26200.9711**；测试后卸载，未改变 GitHub 版默认关联。原始证据为忽略目录 `dist/heic-repro-20261021/store-identity/`、`store-activation/`，测试判定的局限及后续补强见 `STARTUP-CRASH-20261020.md`。
- 本机随后重启到 26H2 的独立 EXE 回归不是再次商店安装，不替代 Win10/11 完整人工、无障碍及其他市场验收。

## 提交背景

2026-10-17：GitHub v1.0.0 已作为正式版 / Latest 发布。对应的 MSIX 已在一次性 Windows runner 完成安装、真实 AUMID 启动、独立配置、升级和卸载检查，并下载核对 SHA-256；经用户确认上传商店草稿后，后台显示 Validated。未签名候选不是公开侧载安装包。当前版本的中英文截图已补齐，Store 一览显示“完成”；年龄分级已保存，Microsoft Store 为 3+。用户已提交微软审核；送审后补跑的 Server 2025 WACK 总体 PASS、13 必需项全过，保留 1 可选失败。本地 Windows 10/11 商店版人工验收仍未完成，不能因已送审或 CI 检查通过而将其标为通过。证据见 `RELEASE-1.0.0-VALIDATION.md`。

- 产品名称：LiteView
- Store ID：9PCG7D394JFC
- 产品版本：1.0.0；MSIX 版本：1.0.0.0
- 平台：Windows 10 2004（19041）及以上 / Windows 11，x64
- 已保存分类：照片 + 视频
- 已保存定价：免费，基准货币 CNY，零售价 0（重新打开页面核对通过）
- 支持地址：https://github.com/Lianzy-Baimiao/LiteView/issues
- 隐私政策地址：https://raw.githubusercontent.com/Lianzy-Baimiao/LiteView/main/docs/PRIVACY.md
- 隐私政策已提交到公开仓库，并于 2026-10-17 验证可匿名访问；商店属性中已填写。

## 发布进度（2026-10-18）

- 产品 **LiteView / 9PCG7D394JFC**，Submission 1 **1152921505702157204**，已认证包为 `LiteView-store-1.0.0.0-x64.msix`。核对的是 LiteView，不是 FeatherMD。
- 发布前 Partner Center 明确显示“你的产品已通过认证过程”，状态为“准备发布”，“立即发布”可用。只读定价页核对：全球 **240** 个现有市场、公开可发现、**CNY 0**；原有未来市场选项仍启用，未作修改。
- 用户亲自点击“立即发布”后，重新核对显示“正在发布”，并说明“你的产品已通过认证过程。它已开始发布，并将很快在 Microsoft Store 中提供”；进度条为提交/预处理/认证完成、发布进行中。助手没有重复点击、撤销或重建/替换提交包。
- 产品标识展开区的 Microsoft Store 深层链接与 Web Store URL 仍显示“产品上线后可用”。因此不提供虚构的已上线链接、不承诺立即搜索可见，也不把本次状态检查说成商店签名包已下载安装验收。下一步只需核对实际发布完成和公开商店交付，不重新送审当前版本。
- 状态证据保存在忽略的 `dist/store-publication-20261018/`：`approved-awaiting-publication.txt/.jpg`、`pricing-before-publication.txt`、`publishing.txt/.jpg`。本次没有修改 GitHub v1.0.0 发行附件、运行本机原生测试或改动 FeatherMD；没有创建自动监控。

## 提交资料及进度（2026-10-17）

- 用户最初授权上传 1.0.0 商店包、填写免费上架草稿而暂不送审；随后用户在后台自行提交。此次跟进只核验状态，没有撤回认证或更改发布设置。
- 发布方式：提交后后台仍显示“单击‘立即发布’时，产品将开始发布”，手动发布暂缓选项仍有效。审核通过不等于自动上架。
- 包：上传 `LiteView-store-1.0.0.0-x64.msix`，SHA-256 为 `2130cb363d94fce37d06f0cef4222dc84795c408a4bda6d0c8a91103eb925b06`；后台显示 `Validated` / 完成。识别为 x64、Windows.Desktop、最低 10.0.19041.0；仅选桌面设备，未授权自动拓展至未来设备系列。
- 定价：提交前核对为 CNY 0；保留后台默认的全球 240 个市场与未来市场选项。此次跟进没有更改市场，不把中国大陆开发者身份等同于只在中国销售。
- 属性：照片 + 视频、公开隐私政策、项目网站和 GitHub Issues 支持地址已保存。隐私问题包含本地访问个人信息，因应用可能打开私人图片和 GPS/EXIF，保留“是，我的产品使用个人信息”，不将“无上传”误写为“完全不使用个人信息”。未填写私人电话、地址，也未宣称完成无障碍认证。
- 商店文案：中文（中国）和英语（美国）的描述、简短描述、各五项功能和各七个关键词已保存，并重新进入页面核对。首次上架的“此版本的新增功能”留空。
- 商店截图：中英文各四张 1500 × 975 PNG（看图、文字箭头、马赛克、GIF 逐帧），均已上传并保存对应语言说明。保存后总览的 Store 一览从“未完成”变为“完成”。截图来自正式 1.0.0 EXE，和 MSIX 内 EXE 字节相同，但不冒充已安装 MSIX 的界面验收；文件与来源见 `images/store-v1.0.0/README.md`。
- 提交选项：已保存 runFullTrust 用途说明；设置为“除非我选择‘立即发布’，否则不发布此提交”。该开关不代替最终提交审核的用户确认。
- 审核说明：在 Additional Testing Info 保存 1807 字符英文操作指引，重新加载后逐字一致。包含离线/无账号、使用非敏感样本、编辑与打码、动图、语言主题、用户确认默认应用及解码限制；凭据表保持为空。原文见 `STORE-REVIEW-NOTES.md`，没有声称 WACK 或商店认证已通过。
- 年龄分级：用户授权 IARC 信息共享后，已按应用实际功能填写问卷；用户在后台完成最后确认并保存。提交前重新进入分级页确认结果已保存，而非预览。详细结果及提交前核对的 ID 状态见下节。
- 10-17 当时尚未完成：Windows 10/11 商店版人工验收、目标桌面环境复测、微软认证及最终发布。后续认证/实际交付见本文开头，人工验收仍有剩余项。Server 2025 的补充 WACK 结果见 `WACK-VALIDATION-NOTES.md`；当次没有撤回送审、替换包或点击发布。
- 后台 `runFullTrust` 警告表示仍需微软批准受限能力；包的 `Validated` 不代表权限已获批或商店认证通过。

### 已保存的年龄分级（IARC 10.3）

- 应用类型：其他所有应用类型（图片工具，不是游戏或社交/通信应用）。
- 发行包内分级相关内容、应用内用户内容交互、推荐/推广的联机内容、有年龄限制的商品/活动、向其他用户共享当前精确位置、应用内数字商品购买、现金/数字资产奖励、浏览器/搜索引擎、主要为新闻/教育产品：均按实际功能回答“否”。没有声明直接取得其他分级委员会分级或计划通过物理介质发行。
- 上述回答不等于不读取本地个人信息：用户图片和 EXIF/GPS 仍可能包含私人信息，原有隐私说明不变。本地查看/保存/复制图片不等于应用提供用户间内容交流服务，用户主动打开的文件也不是随应用发行或由应用推荐的内容。

| 分级系统 | 后台结果 | 来源 |
| --- | --- | --- |
| Microsoft Store | 3+ | Microsoft 映射 |
| IARC 全局 | 3+ | IARC |
| ESRB（美国） | E / 所有人 | IARC |
| PEGI（欧洲） | 3+ | IARC |
| USK（德国） | 所有人 | IARC |
| DJCTQ（巴西） | L / 所有年龄段 | IARC |
| PCBP（俄罗斯） | 0 / 所有年龄段 | IARC |
| CCC（智利） | TE / 所有年龄段 | Microsoft 映射 |

提交前最后核对时，后台“当前分级 ID”显示“待定”；提交后未重新核验该 ID，不宣称正式 IARC 证书已签发。已保存分级不代表商店认证通过。产品功能改变而影响问卷答案时，需要重新填写。

### 已保存的检索与简短文案

中文简短描述：看图、简单编辑和打码，不用来回换软件。离线处理，无需账号，无广告。

中文关键词：图片查看器、图片编辑、马赛克、动图、裁剪、照片浏览、截图打码。

English short description: View, make a quick edit, and redact an image without switching apps. Works offline, with no account or advertising.

English keywords: image viewer; photo editor; redaction; mosaic; animated GIF; crop; offline.

### 已保存的受限能力说明

后台限制 500 字符，保存内容如下：

> LiteView is a Rust/egui Win32 image viewer/editor, packaged as packagedClassicApp at mediumIL. runFullTrust launches the desktop EXE and enables native windows, GPU rendering, file dialogs and clipboard. It reads user-selected images/folders and edits/saves files at the user's request. No elevation, services, drivers, startup tasks, downloaded code, accounts, ads or telemetry. Processing is local. MSIX owns associations; settings use package LocalFolder.

## 中文描述

看图、简单编辑、打码，不用来回换软件。

LiteView 是一个离线图片工具。打开图片后，可以浏览同文件夹的其他图片，用滚轮缩放，拖动查看细节。GIF、APNG 和动态 WebP 可以播放、暂停、调速和逐帧查看，也能把其中一帧单独保存。

需要改图时，直接进入编辑：裁剪、调整尺寸、旋转，或者加上文字、箭头和简单图形。想遮住电话号码、聊天记录等内容，可以框选或用画笔涂抹马赛克、模糊。保存打码图片时会移除 EXIF 和嵌入缩略图；请检查导出效果，轻度打码并不保证内容无法识别。

不需要账号，没有广告。图片在本机处理，不会由 LiteView 自动上传。界面支持中文和英文，并跟随系统切换深浅色。

使用说明：
- 动图支持查看和导出帧，不支持动画编辑。
- HEIC、HEIF、AVIF 等格式可能需要另外安装系统解码扩展。
- RAW 主要显示内嵌预览，PSD 主要读取合并图，不提供专业 RAW 显影或 PSD 图层编辑。
- 默认看图应用仍需你在 Windows 设置中确认。

## English description

View, make a quick edit, and redact an image without switching apps.

LiteView is an offline image viewer with folder navigation, wheel zoom and animated-image playback. Pause GIF, APNG or animated WebP files, step through frames, or save an individual frame.

Use the built-in editor to crop, resize, rotate, add text, arrows and simple shapes. Cover private details with a mosaic or blur brush, or select a rectangular area. Saving a redacted image removes EXIF and embedded thumbnails. Review the result: light blur or mosaic does not guarantee that details are unrecognizable.

No account and no advertising. Images are processed locally and are not automatically uploaded by LiteView. The interface supports English and Chinese, with light and dark themes.

Animated images are view-only, with frame export. HEIC/HEIF/AVIF may require separately installed system codecs. RAW support focuses on embedded previews; PSD support reads the merged image, not editable layers. Windows default-app choices remain under your control.

## 图片与审核说明

- 已上传当前功能截图：`docs/images/store-v1.0.0/`，包含中英文各四张及 SHA-256 清单。旧 `preview-*.png` 仅作为开发版历史图片保留，没有用于本次商店提交。
- `runFullTrust` 用途：Rust/egui Win32 桌面应用在 medium integrity 下运行，读取用户主动选择的本机图片、编辑并保存、访问剪贴板和使用文件对话框；不要求管理员权限，不安装后台服务。
- 文件类型由 MSIX 清单登记。经典右键提供编辑/打码；不宣称 Windows 11 首层现代菜单扩展。
- 无账号、服务器、订阅、应用内购买或登录测试凭据。
- 免费定价与年龄分级已确认并保存；认证及本机交付已核实，后续只复核未确认的证书/市场状态，不预填虚构答案或重复点击发布。
