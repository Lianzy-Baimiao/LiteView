# QuickView 的图片外留白与 LiteView 的背景设置

**QuickView 普通看图时，图片没有铺满窗口的部分默认是深灰棋盘格，不是亮灰色。** 2026-11-30 核对了主线及当时最新的[稳定版 v6.59.2.1](https://github.com/justnullname/QuickView/releases/tag/v6.59.2.1)：两者的[画布默认值](https://github.com/justnullname/QuickView/blob/400c1965da957fadc7bb367df8a6749ba1c6cd5c/QuickView/EditState.h#L1293-L1298)、[预设颜色](https://github.com/justnullname/QuickView/blob/400c1965da957fadc7bb367df8a6749ba1c6cd5c/QuickView/main.cpp#L8338-L8352)和[自定义选色器](https://github.com/justnullname/QuickView/blob/400c1965da957fadc7bb367df8a6749ba1c6cd5c/QuickView/SettingsOverlay.cpp#L2809-L2827)一致。

## QuickView 实际画了什么

- **画布而非面板。** 默认 `CanvasColor = 2`（网格）。查看器按窗口宽高更新独立背景层，不检查图片是否透明；即使是完全不透明的 JPEG，图外留白也有这个网格。底色 RGB 三通道都是 `0.18`（约 `#2E2E2E`），每隔一格叠加 5% 白色，方格边长 16 像素。[配置](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/EditState.h#L1302-L1307) · [底色与窗口尺寸](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/main.cpp#L8617-L8658) · [棋盘绘制](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/CompositionEngine.cpp#L1579-L1605)。
- **浅色界面不等于浅色画布。** 普通画布按单独的画布设置取色：「黑色」约 `#141414`，「白色」约 `#F2F2F2`。在「设置 → 界面 → 背景 → 画布颜色」还可选「网格」「自定义」「特效」；选「自定义」才显示色块，点击打开 Windows 的 RGB 选色器。色值会写入配置。[取色分支](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/main.cpp#L8621-L8632) · [选项及选色器](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/SettingsOverlay.cpp#L2791-L2838) · [保存 RGB](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/main.cpp#L5861-L5866)。
- **特殊模式另算。** Windows 11 的「特效」可用 Mica / Mica Alt / Acrylic；Windows 10 的画布回退到深灰。临摹模式让留白透明并关掉网格；幻灯片的「聚光灯」关闭网格，另画由中心向四周变暗的黑色渐变。[系统背景特效](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/main.cpp#L5509-L5519) · [回退与透明模式](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/main.cpp#L8626-L8658) · [聚光灯绘制](https://github.com/justnullname/QuickView/blob/4c9e0f80fb10353334e96f7564b269c0eb56e105/QuickView/CompositionEngine.cpp#L1552-L1575)。

## LiteView 的做法

LiteView 的「设置 → 查看 → 背景」已有跟随主题、黑色、白色、棋盘格。[默认跟随主题](https://github.com/Lianzy-Baimiao/LiteView/blob/49aa203603a796a4774250f769a0a15b8578a435/src/settings.rs#L43-L50)，此时浅色为 `#F3F3F3`、深色为 `#1C1C1C`。因此浅色主题下看到的亮灰确实是 LiteView 的画布色。[主题色](https://github.com/Lianzy-Baimiao/LiteView/blob/49aa203603a796a4774250f769a0a15b8578a435/src/ui/theme.rs#L25-L44) · [背景设置](https://github.com/Lianzy-Baimiao/LiteView/blob/49aa203603a796a4774250f769a0a15b8578a435/src/app/settings_ui.rs#L235-L243)。

**保留跟随主题的默认值；选「自定义…」后才显示色块。** 选色后立即预览；切回其他预设不会清除上次选的颜色。自定义色只用于查看模式里原本就该填色的画布，不覆盖[图片透明区的棋盘格或无边框透桌面](https://github.com/Lianzy-Baimiao/LiteView/blob/49aa203603a796a4774250f769a0a15b8578a435/src/app/canvas.rs#L42-L71)，也不改变图片像素和窗口边框。
