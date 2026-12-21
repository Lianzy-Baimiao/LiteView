//! 界面文字：简体中文（默认）、English。`tr()` 取当前语言的文字表。

use std::sync::atomic::{AtomicBool, Ordering};

use crate::settings::Language;

macro_rules! strings {
    ($($key:ident: $zh:expr, $en:expr;)*) => {
        pub struct Strings { $(pub $key: &'static str,)* }
        pub static ZH: Strings = Strings { $($key: $zh,)* };
        pub static EN: Strings = Strings { $($key: $en,)* };
        #[cfg(test)]
        #[test]
        fn translations_are_complete_and_placeholders_match() {
            $(
                assert!(!$en.trim().is_empty(), "missing English string: {}", stringify!($key));
                assert_eq!($zh.matches("{}").count(), $en.matches("{}").count(), "placeholder mismatch: {}", stringify!($key));
                assert!(!$en.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)), "untranslated English string: {}", stringify!($key));
            )*
        }
    };
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn tr() -> &'static Strings {
    if ENGLISH.load(Ordering::Relaxed) { &EN } else { &ZH }
}

pub fn set_language(lang: Language) {
    let english = match lang {
        Language::ZhCn => false,
        Language::En => true,
        Language::Auto => sys_locale::get_locale().is_some_and(|l| !l.to_ascii_lowercase().starts_with("zh")),
    };
    ENGLISH.store(english, Ordering::Relaxed);
}

/// 依次替换 `{}`
pub fn fill(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut parts = template.split("{}");
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for (i, part) in parts.enumerate() {
        if let Some(a) = args.get(i) {
            out.push_str(&a.to_string());
        }
        out.push_str(part);
    }
    out
}

strings! {
    webp_lossless: "WebP 无损压缩", "Lossless WebP";
    webp_quality: "WebP 有损品质", "Lossy WebP quality";
    saved_unverified: "文件已写入 {}，但读回校验失败。编辑内容仍保留，请检查文件后再关闭。", "File written to {}, but verification failed. Edits are kept; check the file before closing.";
    rotation_reload_failed: "旋转已写入，但重新加载失败。后续操作已取消，请检查文件。", "Rotation saved, but reloading failed. Pending actions were canceled. Please check the file.";
    export_new_file: "请另选文件名，避免用单帧覆盖原动画。", "Choose another file name to avoid replacing the animation with a single frame.";
    save_drops_exif: "此格式不保留 EXIF。", "This format does not preserve EXIF.";
    save_drops_icc: "此格式不保留 ICC 色彩配置，其他软件中的颜色可能不同。", "This format does not preserve ICC profiles; colors may differ in other apps.";
    save_flattens_alpha: "透明区域保存为白色背景；当前画布及撤销记录保留透明度。", "Transparency is flattened onto white in the file; the canvas and undo history keep alpha.";
    save_binary_alpha: "GIF 仅支持全透明或不透明，半透明像素会被量化。", "GIF only supports binary transparency; partial alpha is quantized.";
    app_name: "LiteView", "LiteView";
    // 工具栏
    prev: "上一张", "Previous";
    next: "下一张", "Next";
    zoom_in: "放大", "Zoom in";
    zoom_out: "缩小", "Zoom out";
    fit: "适应窗口", "Fit to window";
    actual: "原始大小", "Actual size";
    rotation_options: "旋转与拉直", "Rotation and straightening";
    straighten_photo: "拉直照片…", "Straighten photo…";
    rotate_cw: "顺时针旋转", "Rotate clockwise";
    rotate_ccw: "逆时针旋转", "Rotate counterclockwise";
    flip_h: "水平翻转", "Flip horizontal";
    flip_v: "垂直翻转", "Flip vertical";
    edit: "编辑", "Edit";
    mosaic: "打码", "Redact";
    delete: "删除", "Delete";
    info: "图片信息", "Image info";
    thumbnails_on: "开启文件夹缩略图", "Enable folder thumbnails";
    thumbnails_off: "关闭文件夹缩略图", "Disable folder thumbnails";
    settings: "设置", "Settings";
    open: "打开图片", "Open image";
    paste: "粘贴", "Paste";
    fullscreen: "全屏", "Full screen";
    play: "播放", "Play";
    pause: "暂停", "Pause";
    frame_prev: "上一帧", "Previous frame";
    frame_next: "下一帧", "Next frame";
    capture_frame: "截图并保存当前帧", "Save current frame";
    pause_to_capture: "暂停后可截取当前帧", "Pause to save the current frame";
    speed: "播放速度", "Playback speed";
    anim_no_edit: "动图不支持编辑", "Animated images can't be edited";
    // 右键菜单
    open_file: "打开文件…", "Open file…";
    copy_image: "复制图片", "Copy image";
    copy_animation: "复制动图原文件", "Copy animation file";
    copy_frame: "复制当前帧", "Copy current frame";
    copy_path: "复制文件路径", "Copy file path";
    save_as: "另存为…", "Save as…";
    export_frame: "导出当前帧…", "Export current frame…";
    rename: "重命名", "Rename";
    set_wallpaper: "设为桌面背景", "Set as desktop background";
    show_in_folder: "在资源管理器中显示", "Show in folder";
    show_in_folder_mac: "在访达中显示", "Show in Finder";
    show_in_folder_linux: "打开所在文件夹", "Open containing folder";
    open_with: "打开方式…", "Open with…";
    // 轻提示
    copied: "已复制", "Copied";
    saved: "已保存", "Saved";
    trashed: "已移到回收站", "Moved to Recycle Bin";
    trashed_mac: "已移到废纸篓", "Moved to Trash";
    deleted: "已删除", "Deleted";
    wrapped_first: "已回到第一张", "Back to the first image";
    wrapped_last: "已跳到最后一张", "Jumped to the last image";
    at_last: "已经是最后一张", "This is the last image";
    at_first: "已经是第一张", "This is the first image";
    clipboard_image: "剪贴板图片", "Clipboard image";
    image_files: "图片", "Images";
    all_files: "所有文件", "All files";
    only_one: "只有这一张图片", "This is the only image";
    nothing_to_paste: "剪贴板里没有图片", "No image on the clipboard";
    // 空状态
    empty_hint: "或把图片拖到这里，{} 粘贴", "or drop an image here, {} to paste";
    // 打不开
    cannot_open: "无法打开此图片", "Can't open this image";
    err_unsupported: "不支持这种格式", "This format isn't supported";
    err_corrupt: "文件已损坏或不完整", "The file is damaged or incomplete";
    err_codec: "缺少系统解码扩展", "A system codec is missing";
    err_codec_heic: "需要从微软商店安装「HEIF 图像扩展」和「HEVC 视频扩展」", "Install “HEIF Image Extensions” and “HEVC Video Extensions” from the Microsoft Store";
    err_codec_vp9: "需要从微软商店安装「VP9 视频扩展」", "Install “VP9 Video Extensions” from the Microsoft Store";
    err_denied: "没有访问权限", "Access denied";
    err_not_found: "文件已被删除或移动", "The file was deleted or moved";
    reduced_load: "加载缩小预览", "Load reduced preview";
    reduced_label: "只读预览", "Read-only preview";
    reduced_failed: "无法生成缩小预览", "Reduced preview unavailable";
    err_too_large: "图片过大", "The image is too large";
    open_other: "用其它程序打开", "Open with another app";
    get_from_store: "去微软商店安装", "Get it from the Microsoft Store";
    // 确认框
    delete_title: "删除这张图片？", "Delete this image?";
    delete_body_trash: "文件会移到回收站。", "The file will be moved to the Recycle Bin.";
    delete_body_trash_mac: "文件会移到废纸篓。", "The file will be moved to the Trash.";
    delete_body_forever: "文件会被彻底删除，不能恢复。", "The file will be permanently deleted. This can't be undone.";
    delete_btn: "删除", "Delete";
    delete_forever_btn: "彻底删除", "Delete permanently";
    cancel: "取消", "Cancel";
    dont_ask: "不再询问", "Don't ask again";
    rotate_save_title: "保存旋转？", "Save rotation?";
    rotate_save_body: "旋转后的图片还没有保存。", "The rotated image hasn't been saved.";
    rotate_save_tag: "JPEG、TIFF 只改方向标记，画质无损。", "For JPEG and TIFF only the orientation tag changes, so there is no quality loss.";
    rotate_cannot_save: "这种图不能把旋转存回原文件（动图、多帧等），可以用「另存为」", "Rotation can't be saved back into this kind of file (animations and the like). Use Save As instead.";
    rotate_tag_unwritable: "这个文件的方向标记改不了（文件结构特殊），可以用「另存为」", "This file's orientation tag can't be changed (unusual file layout). Use Save As instead.";
    save: "保存", "Save";
    dont_save: "不保存", "Don't save";
    failed: "失败：{}", "Failed: {}";
    // 设置
    s_general: "常规", "General";
    s_view: "查看", "Viewing";
    s_anim: "动图", "Animation";
    s_edit: "编辑", "Editing";
    s_assoc: "文件关联", "File associations";
    s_about: "关于", "About";
    s_language: "语言", "Language";
    s_follow_system: "跟随系统", "System";
    s_accent: "强调色", "Accent color";
    s_custom: "自选", "Custom";
    wallpaper_set: "已设为桌面背景", "Set as desktop background";
    s_theme: "主题", "Theme";
    s_light: "浅色", "Light";
    s_dark: "深色", "Dark";
    s_confirm_delete: "删除前确认", "Confirm before deleting";
    s_frame_cap: "省电模式", "Power saving";
    s_frame_cap_auto: "自动", "Auto";
    s_frame_cap_60: "60 Hz", "60 Hz";
    s_frame_cap_off: "不限", "Off";
    s_frame_cap_hint: "只影响拖动、缩放、动图等连续画面，静止时不画。自动：高刷新率屏降到不低于 60 帧的均匀帧率（144 Hz → 72）", "Only affects continuous motion (drag, zoom, animations); nothing is drawn while idle. Auto: high-refresh screens use an even rate of at least 60 fps (144 Hz → 72)";
    s_wrap: "到最后一张后回到第一张", "Wrap around at the end of the folder";
    s_multi_window: "多窗口模式", "Multiple windows";
    s_multi_window_hint: "打开图片文件时每次开一个新窗口，可以同时看几张；关掉时都在已经开着的窗口里打开", "Each image file you open gets its own window, so you can view several at once. When off, they open in the window that's already open.";
    s_fit: "打开时", "When opening";
    s_fit_fit: "适应窗口", "Fit to window";
    s_fit_actual: "原始大小", "Actual size";
    s_fit_width: "适应宽度", "Fit width";
    s_wheel: "滚轮", "Mouse wheel";
    s_wheel_zoom: "缩放", "Zoom";
    s_wheel_nav: "上一张 / 下一张", "Previous / next";
    s_reverse_zoom: "反转滚轮缩放方向", "Reverse wheel zoom";
    s_flip_interval: "长按翻页间隔（毫秒）", "Hold to navigate (ms per image)";
    s_reverse_navigation: "反转滚轮翻图方向", "Reverse wheel navigation";
    s_reverse_thumbnail_scroll: "反转缩略图滚轮方向", "Reverse thumbnail scrolling";
    s_wheel_hint: "按 {} 切换滚轮功能，Ctrl+滚轮始终缩放。", "Use {} to switch wheel modes. Ctrl+wheel always zooms.";
    wheel_zoom: "滚轮：缩放", "Mouse wheel: zoom";
    wheel_nav: "滚轮：上一张 / 下一张", "Mouse wheel: previous / next";
    s_smooth: "缩放动画", "Smooth zoom";
    s_inertia: "拖动惯性", "Drag inertia";
    s_background: "背景", "Background";
    s_bg_theme: "跟随主题", "Theme";
    s_bg_black: "黑", "Black";
    s_bg_white: "白", "White";
    s_bg_checker: "棋盘格", "Checkerboard";
    s_bg_custom: "自定义…", "Custom…";
    s_margin_opacity: "留白不透明度", "Margin opacity";
    s_opacity_auto: "自动", "Auto";
    s_opacity_auto_tip: "恢复默认：普通图片留白不透明；原本透出桌面的透明图保持原样。", "Restore the default: opaque margins for ordinary images; keep the existing see-through effect for transparent images.";
    s_opacity_hint: "仅在未最大化的无边框窗口中透出桌面，不影响图片和工具栏。", "Only the margins of a non-maximized borderless window show the desktop. The image and toolbar are unchanged.";
    s_opacity_restart: "以无边框模式重新打开 LiteView 后，留白才能透出桌面。", "Restart LiteView in borderless mode to let the margins show the desktop.";
    s_opacity_unavailable: "此设备当前无法透出桌面，留白仍按不透明显示。", "Desktop transparency is unavailable on this device; the margins remain opaque.";
    s_double: "双击", "Double-click";
    s_double_fit: "适应窗口 / 100%", "Fit / 100%";
    s_double_full: "全屏", "Full screen";
    s_double_close: "关闭窗口", "Close window";
    s_preload: "预读前后几张", "Preload neighbors";
    s_cache: "缓存上限（MB）", "Cache limit (MB)";
    s_toolbar_pinned: "始终显示底部工具栏", "Always show the bottom toolbar";
    s_hide_toolbar_fullscreen: "全屏时自动隐藏工具栏", "Auto-hide toolbar in fullscreen";
    s_thumbnail_strip: "底部显示同文件夹缩略图", "Show folder thumbnails at the bottom";
    s_thumbnail_strip_hint: "缩略图跟随底部工具栏显示。滚轮或拖动浏览，点击切图。按需加载，缓存仅保留在内存中。", "Thumbnails appear with the bottom toolbar. Scroll or drag to browse and click to open. Thumbnails load on demand and stay in memory.";
    s_thumbnail_multi_hint: "性能提示：多窗口同时开启缩略图时，内存占用随窗口数增加，同时生成缩略图可能增加 CPU 负载。窗口较多时，建议按需关闭缩略图。", "Performance tip: Enabling thumbnails in multiple windows increases memory use with each window. Generating thumbnails simultaneously can increase CPU load. Consider turning thumbnails off when many windows are open.";
    thumbnail_multi_toast: "多窗口缩略图会增加内存和 CPU 占用", "Thumbnails in multiple windows increase memory and CPU use";
    thumbnail_loading: "正在加载缩略图", "Loading thumbnail";
    thumbnail_unavailable: "暂无缩略图，点击打开图片", "Preview unavailable; click to open the image";
    s_nearest: "放大超过多少改用最近邻（%）", "Show pixels above zoom (%)";
    s_sort: "排序", "Sort by";
    s_sort_name: "文件名", "Name";
    s_sort_time: "修改时间", "Date modified";
    s_sort_size: "大小", "Size";
    s_sort_type: "类型", "Type";
    s_sort_desc: "降序", "Descending";
    s_sort_explorer: "跟随资源管理器", "File Explorer";
    s_sort_explorer_hint: "从资源管理器打开时，和那个窗口里的顺序一样（排序、分组都照它）；其他方式打开时按文件名", "Opened from File Explorer: same order as that window, including sorting and groups. Otherwise by name.";
    lock_zoom: "锁定缩放：切图时保持缩放比例（同样尺寸的图连位置也保持）", "Lock zoom: keep the zoom when changing images (and the position for images of the same size)";
    s_fit_window: "窗口适应图片大小", "Resize window to fit the image";
    s_autoplay: "打开时自动播放", "Play automatically";
    s_always_loop: "始终循环（忽略文件里的次数）", "Always loop (ignore the file's play count)";
    s_anim_cache: "帧缓存上限（MB）", "Frame cache limit (MB)";
    s_confirm_overwrite: "覆盖原图前确认", "Confirm before overwriting";
    s_jpeg_quality: "JPEG 质量", "JPEG quality";
    s_version: "版本 {}", "Version {}";
    s_gpu: "图形接口：{}", "Graphics API: {}";
    s_gpu_skipped: "已跳过：{}（在这台电脑上启动失败过）", "Skipped: {} (failed to start on this PC before)";
    s_last_problem: "上次的问题：{}", "Last problem: {}";
    gpu_no_first_frame: "没有画出第一帧就退出或卡住", "Exited or froze before the first frame";
    gpu_no_adapter: "没有找到可用的显卡接口", "No usable graphics API was found";
    startup_failed: "LiteView 无法启动。\n\n{}\n\n详细记录在：{}", "LiteView could not start.\n\n{}\n\nDetails were saved in: {}";
    s_license: "MIT 开源许可。图标：Fluent UI System Icons（MIT）。", "MIT licensed. Icons: Fluent UI System Icons (MIT).";
    s_open_config: "打开配置文件所在目录", "Open settings folder";
    s_homepage: "项目主页", "Project page";
    s_coming: "下一个版本提供", "Coming in the next version";
    s_keys: "快捷键", "Shortcuts";
    keys_first: "第一张", "First image";
    keys_last: "最后一张", "Last image";
    keys_refresh_folder: "刷新文件夹顺序", "Refresh folder order";
    keys_toggle_wheel: "切换滚轮功能", "Switch wheel mode";
    mouse_left: "鼠标左键", "Left click";
    mouse_right: "鼠标右键", "Right click";
    mouse_middle: "鼠标中键", "Middle click";
    mouse_back: "鼠标侧键 1", "Mouse 4";
    mouse_forward: "鼠标侧键 2", "Mouse 5";
    s_sort_refresh: "更改排序后，按 {} 刷新。", "Press {} to refresh after changing the order.";
    keys_play: "播放 / 暂停", "Play / pause";
    keys_smaller: "减小画笔", "Decrease brush size";
    keys_larger: "增大画笔", "Increase brush size";
    keys_hint: "点击快捷键后按下键盘或鼠标按键，支持组合键。Esc 取消录入。鼠标快捷键在画布上生效。", "Click a shortcut, then press a key or mouse button with optional modifiers. Esc cancels. Mouse shortcuts apply on the canvas.";
    keys_record: "请按键或点击鼠标…", "Press a key or click…";
    keys_reset: "恢复默认", "Reset";
    keys_reset_all: "重置本页", "Reset this mode";
    keys_taken: "已用于“{}”", "Already used by {}";
    keys_reserved: "此按键已保留，请换一个", "Reserved key. Try another.";
    keys_view_help: "按住翻图键连续翻图。Ctrl+滚轮缩放，拖动平移。Esc 关闭浮层、退出全屏或关闭窗口。", "Hold a navigation key to keep paging. Ctrl+wheel zooms. Drag to pan. Esc dismisses panels, leaves fullscreen or closes the window.";
    keys_edit_help: "空格加拖动或按住中键平移。方向键移动选区，按住 Shift 每次移动 10 像素。Enter 应用裁剪，Esc 取消当前操作或退出编辑。", "Pan with Space+drag or middle-drag. Arrow keys move the selection, Shift moves it by 10 pixels. Enter applies the crop. Esc cancels the current operation or leaves the editor.";
    close: "关闭", "Close";
    borderless: "无边框", "Borderless";
    borderless_keep_size: "无边框时保留窗口大小", "Keep window size when borderless";
    borderless_outline: "无边框时显示细边框", "Show outline when borderless";
    keys_drag_window_tip: "仅查看时可用，全屏时禁用。普通窗口最大化时须先还原；无边框窗口可直接拖出还原。Shift + 拖动可在图片超出窗口时强制移动窗口。", "Available while viewing, outside fullscreen. Restore a maximized normal window first; borderless windows can be dragged out of maximized mode. Shift + drag moves the window even when the image is larger than it.";
    always_on_top: "窗口置顶", "Always on top";
    rotate_flip: "旋转和翻转", "Rotate and flip";
    file_menu: "文件", "File";
    window_menu: "窗口", "Window";
    toolbar_outside: "工具栏放不下时放到图片下面", "Toolbar below the image when it doesn't fit";
    toolbar_outside_tip: "无边框、窗口比底部工具栏还窄时，把工具栏放到图片下面单独的小窗口里，不再被截断", "When borderless and the window is narrower than the bottom toolbar, the toolbar goes in a small window of its own under the image instead of being cut off";
    minimize: "最小化", "Minimize";
    maximize: "最大化", "Maximize";
    restore_window: "还原", "Restore";
    see_through_restart: "重新打开 LiteView 后，无边框窗口里图片透明的地方才会透出桌面", "Reopen LiteView to let transparent parts of the image show the desktop in the borderless window";
    borderless_tip:"无边框：鼠标移到顶部出现标题栏，拖图片移动窗口；{} 恢复", "Borderless: the title bar appears at the top, drag the image to move the window; {} to go back";
    name_exists: "已有同名文件", "A file with that name already exists";
    // 图片信息
    i_name: "文件名", "Name";
    i_folder: "位置", "Folder";
    i_dims: "尺寸", "Dimensions";
    i_size: "文件大小", "File size";
    i_format: "格式", "Format";
    i_frames: "帧", "Frames";
    i_frames_fmt: "{} 帧，{} 秒", "{} frames, {} s";
    i_modified: "修改时间", "Modified";
    i_camera: "相机", "Camera";
    i_lens: "镜头", "Lens";
    i_aperture: "光圈", "Aperture";
    i_shutter: "快门", "Shutter";
    i_iso: "ISO", "ISO";
    i_focal: "焦距", "Focal length";
    i_taken: "拍摄时间", "Taken";
    i_gps: "GPS 位置", "GPS location";
    i_gps_show: "显示 GPS 位置", "Show GPS location";
    // 编辑工具栏
    undo: "撤销", "Undo";
    redo: "重做", "Redo";
    t_select: "选择", "Select";
    t_crop: "裁剪到选区", "Crop to selection";
    t_crop_tool: "裁剪", "Crop";
    crop_ratio: "裁剪比例", "Crop ratio";
    crop_custom: "自定义", "Custom";
    crop_swap: "交换宽高", "Swap width and height";
    straighten: "拉直", "Straighten";
    trim_edges: "自动裁去空白边缘", "Trim empty edges";
    reset_angle: "重置角度", "Reset angle";
    crop_free: "自由", "Free";
    crop_original: "原图比例", "Original";
    crop_apply: "应用裁剪", "Apply crop";
    crop_cancel: "取消裁剪", "Cancel crop";
    crop_hint: "拖动四角调整范围，框内拖动可移动", "Drag corners to resize; drag inside to move";
    t_resize: "调整大小", "Resize";
    t_rotate: "旋转 / 翻转", "Rotate / flip";
    rotate_180: "旋转 180°", "Rotate 180°";
    t_pencil: "铅笔", "Pencil";
    t_brush: "刷子", "Brush";
    t_eraser: "橡皮擦", "Eraser";
    t_fill: "颜料桶", "Fill";
    t_picker: "取色器", "Color picker";
    t_text: "文字", "Text";
    t_shape: "形状", "Shapes";
    t_redact: "打码", "Redact";
    color1: "主色（左键）", "Primary color (left click)";
    color2: "辅色（右键）", "Secondary color (right click)";
    swap_colors: "交换主色与辅色", "Swap colors";
    custom_color: "自定义颜色", "Custom color";
    recent: "最近使用", "Recent";
    done: "完成", "Done";
    done_hint: "保存并回到查看", "Save and go back to viewing";
    copy_and_exit: "复制到剪贴板并退出", "Copy to clipboard and exit";
    more: "更多", "More";
    // 属性栏
    p_brush: "画笔", "Brush";
    p_rect: "框选", "Rectangle";
    p_mosaic: "马赛克", "Mosaic";
    p_blur: "模糊", "Blur";
    p_smear: "涂抹", "Smudge";
    p_solid: "纯色", "Solid";
    p_redact_color: "覆盖颜色", "Cover color";
    p_follow_primary: "跟随主色", "Follow primary";
    p_size: "大小", "Size";
    p_level: "强度", "Strength";
    p_width: "粗细", "Width";
    p_opacity: "不透明度", "Opacity";
    p_highlighter: "荧光笔", "Highlighter";
    p_tolerance: "容差", "Tolerance";
    p_erase_to: "擦成", "Erase to";
    p_transparent: "透明", "Transparent";
    p_secondary: "辅色", "Secondary color";
    p_outline: "轮廓", "Outline";
    p_fill: "填充", "Fill";
    p_font: "字体", "Font";
    p_text_bg: "背景填辅色", "Fill background";
    p_bold: "粗体", "Bold";
    p_italic: "斜体", "Italic";
    p_underline: "下划线", "Underline";
    p_strike: "删除线", "Strikethrough";
    p_select_hint: "拖动框选；拖动选区内部可移动，拉四周的点可缩放", "Drag to select; drag inside to move, drag the handles to resize";
    p_picker_hint: "左键取主色，右键取辅色", "Left click picks the primary color, right click the secondary";
    p_select_all: "全选", "Select all";
    shape_line: "直线", "Line";
    shape_arrow: "箭头", "Arrow";
    shape_rect: "矩形", "Rectangle";
    shape_round: "圆角矩形", "Rounded rectangle";
    shape_ellipse: "椭圆", "Ellipse";
    // 状态栏、提示
    st_sel: "选区 {} × {}", "Selection {} × {}";
    need_selection: "先用「选择」拖出一个区域", "Drag out a selection first";
    edit_8bit: "编辑后保存为 8 位", "Saved as 8-bit after editing";
    edit_large: "图片很大，编辑可能会慢", "This image is large; editing may be slow";
    saving: "正在保存…", "Saving…";
    copying: "正在复制…", "Copying…";
    cut: "剪切", "Cut";
    delete_sel: "删除", "Delete";
    // 对话框
    exit_edit_title: "保存修改？", "Save changes?";
    exit_edit_body: "图片有未保存的修改。", "The image has unsaved changes.";
    overwrite_title: "覆盖原图？", "Overwrite the original?";
    overwrite_body: "原来的图片会被替换，不能恢复。", "The original image will be replaced. This can't be undone.";
    overwrite_btn: "覆盖保存", "Overwrite";
    expand_title: "粘贴的图片比画布大", "The pasted image is larger than the canvas";
    expand_body: "扩大画布以放下整张图片？", "Enlarge the canvas to fit the whole image?";
    expand_btn: "扩大画布", "Enlarge canvas";
    keep_size: "保持大小", "Keep size";
    resize_title: "调整大小", "Resize";
    by_percent: "百分比", "Percentage";
    by_pixels: "像素", "Pixels";
    r_width: "宽", "Width";
    r_height: "高", "Height";
    keep_ratio: "保持宽高比", "Keep aspect ratio";
    save_options: "保存选项", "Save options";
    keep_meta: "保留 EXIF（相机信息、拍摄时间、GPS 位置）", "Keep EXIF (camera, date taken, GPS location)";
    keep_meta_redacted: "图片打过码。EXIF 里可能有位置等信息，默认不保留。", "This image was redacted. EXIF may contain your location, so it's not kept by default.";
    s_keep_meta: "保存时保留 EXIF（打过码的图不保留）", "Keep EXIF when saving (never for redacted images)";
    s_undo_steps: "撤销步数", "Undo steps";
    s_undo_mb: "撤销内存上限（MB）", "Undo memory limit (MB)";
    s_redact_default: "打码方式", "Redaction mode";
    s_redact_effect: "打码效果", "Redaction effect";
    // 文件关联
    assoc_desc: "轻量看图：看图、编辑、打码", "Lightweight image viewer with editing and redaction";
    ctx_edit_with: "用 LiteView 编辑", "Edit with LiteView";
    ctx_mosaic_with: "用 LiteView 打码", "Redact with LiteView";
    a_registered: "已添加到系统「打开方式」。勾选不会取消已有的默认设置。", "Added to Open with. Changing this selection does not undo existing defaults.";
    a_not_registered: "尚未注册；仅勾选格式不会修改系统。", "Not registered. Selecting formats alone makes no system changes.";
    a_note: "先选想用 LiteView 打开的格式，再去 Windows 确认。已设好的不用重复选。", "Choose formats, then confirm in Windows. Formats already set need no further action.";
    a_packaged_note: "商店版已随安装登记图片格式。这里勾选的是要检查的范围，默认应用仍由你在 Windows 中确认。", "The Store package registers image formats at installation. Select a checklist here, then confirm defaults in Windows.";
    a_packaged_steps: "点击前往商店版 LiteView 的默认应用设置。若打开的是首页，请搜索 LiteView；与安装版并存时，请注意区分。", "Open default-app settings for the Store edition. If the overview opens, search for LiteView. Choose the Store edition if both editions are installed.";
    a_packaged_managed: "格式和右键菜单由 Windows 随商店包安装、更新和卸载，无需手动注册。", "Windows manages formats and context menus when installing, updating or uninstalling the Store package.";
    a_groups: "常用|更多格式|专业|相机 RAW", "Common|More|Professional|Camera RAW";
    a_open_settings: "前往系统设置", "Open Windows Settings";
    a_choose_formats: "选择图片格式", "Choose image formats";
    a_unregister: "移除打开方式注册", "Remove Open with registration";
    a_common: "常用格式", "Common formats";
    a_select_all: "全部格式", "All formats";
    a_clear: "清空选择", "Clear selection";
    a_is_default: " · 已默认", " · Default";
    a_pending: " · 待设置", " · Pending";
    a_progress: "已设为默认 {} / {} 种", "Default for {} / {} selected formats";
    a_pending_count: "还有 {} 种需要确认。返回本页后自动刷新。", "{} still need confirmation. Status refreshes when you return.";
    a_empty: "请至少选择一种格式。清空选择不会取消已有的关联。", "Select at least one format. Clearing this selection does not remove existing associations.";
    a_complete: "所选格式都已默认使用 LiteView。", "All selected formats already default to LiteView.";
    a_refresh: "刷新状态", "Refresh status";
    a_only_pending: "只看所选的待设置格式", "Only show selected pending formats";
    a_system_steps: "按钮会登记所选格式，不会自动接管默认应用。在系统里点扩展名并选 LiteView；若打开的是首页，先搜索 LiteView。", "The button registers selected formats, not defaults. In Settings, select each extension and choose LiteView. If the overview opens, search for LiteView first.";
    a_open_failed: "格式已登记，但未能打开系统设置。请手动进入「设置 → 应用 → 默认应用」，搜索 LiteView。详情：{}", "Formats registered, but Settings could not open. Go to Settings > Apps > Default apps and search for LiteView. Details: {}";
    a_remove_note: "这会移除 LiteView 登记的所有格式和右键菜单。若某些格式正默认使用 LiteView，请先在系统设置中改选其他应用；此操作不会替你选择新的默认应用。", "This removes all LiteView format registrations and context menus. If LiteView is the default, choose another app in Settings first; removal does not choose a replacement.";
    a_windows_only: "文件关联目前只支持 Windows。", "File associations are Windows-only for now.";
    a_removed: "已移除打开方式注册", "Open with registration removed";
    ask_title: "设为默认看图软件？", "Make LiteView your default image viewer?";
    ask_body: "先选择图片格式，再到 Windows 设置里确认。不会自动替换你现在的默认应用。", "Choose image formats, then confirm in Windows Settings. Your current defaults will not be replaced automatically.";
    ask_later: "以后再说", "Later";
    ask_never: "不再询问", "Don't ask again";
    print: "打印…", "Print…";
    pr_title: "打印", "Print";
    pr_printer: "打印机", "Printer";
    pr_default: "（默认）", " (default)";
    pr_paper: "纸张", "Paper";
    pr_orientation: "方向", "Orientation";
    pr_auto: "自动", "Auto";
    pr_portrait: "纵向", "Portrait";
    pr_landscape: "横向", "Landscape";
    pr_size: "尺寸", "Size";
    pr_fit: "适合页面", "Fit to page";
    pr_custom: "指定尺寸", "Custom";
    pr_actual: "实际大小", "Actual size";
    pr_width: "宽", "Width";
    pr_height: "高", "Height";
    pr_5in: "5 寸", "3.5×5 in";
    pr_6in: "6 寸", "4×6 in";
    pr_actual_dpi: "按图片记录的 {} DPI", "From the image's {} DPI";
    pr_no_dpi: "这张图没有记录分辨率，按适合页面打印", "This image has no recorded resolution; it prints fitted to the page";
    pr_copies: "份数", "Copies";
    pr_more: "更多设置", "More settings";
    pr_margin: "边距", "Margin";
    pr_properties: "打印机属性…", "Printer properties…";
    pr_print: "打印", "Print";
    pr_info: "打印尺寸 {} × {} mm，约 {} PPI", "Print size {} × {} mm, about {} PPI";
    pr_low_res: "清晰度偏低，打印出来可能发虚", "Low resolution: the print may look soft";
    pr_over: "超出可打印区域 {} mm，超出的部分会被裁掉", "Exceeds the printable area by {} mm; that part will be cut off";
    pr_use_fit: "改用适合页面", "Use Fit to page";
    pr_frame: "动图：打印第 {} 帧", "Animation: prints frame {}";
    pr_unprintable: "灰色是打印机印不到的边", "Grey edges are outside the printer's printable area";
    pr_loading: "正在读取打印机…", "Reading printers…";
    pr_reading: "正在读取打印机设置…", "Reading printer settings…";
    pr_none: "没有找到打印机。可在 Windows 设置 → 蓝牙和其他设备 → 打印机和扫描仪中添加", "No printer found. Add one in Windows Settings → Bluetooth & devices → Printers & scanners";
    pr_spooler: "Windows 打印服务（Print Spooler）没有运行", "The Windows print service (Print Spooler) is not running";
    pr_preparing: "正在准备图片…", "Preparing the image…";
    pr_sending: "正在交给打印机…", "Sending to the printer…";
    pr_sent: "已交给打印机", "Sent to the printer";
    pr_cancelled: "已取消打印", "Printing cancelled";
    pr_failed: "打印失败：{}", "Printing failed: {}";
    pr_file_filter: "打印输出", "Print output";
    pr_bad_margin: "边距太大，纸上没有地方可印", "The margin is too large: nothing fits on the paper";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_placeholders() {
        assert_eq!(fill("帧 {} / {}", &[&3, &10]), "帧 3 / 10");
        assert_eq!(fill("no args", &[]), "no args");
        assert_eq!(fill("{} {}", &[&"a"]), "a ");
    }
}
