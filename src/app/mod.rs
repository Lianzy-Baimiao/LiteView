//! 窗口与交互。`state` 打开 / 切换图片，`canvas` 画图与鼠标，`input` 键盘，`chrome` 浮动工具栏，
//! `menu` 右键菜单与确认框，`actions` 复制、粘贴、删除、另存为等。

mod actions;
#[cfg(windows)]
mod assoc_ui;
mod canvas;
mod chrome;
pub(crate) mod edit;
mod flip;
mod frameless;
#[cfg(windows)]
mod host;
pub(crate) mod info;
mod input;
mod menu;
mod pacing;
mod reduced;
#[cfg(windows)]
mod print_ui;
mod settings_ui;
mod shortcut_ui;
mod state;
mod thumbnails;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use crate::decode::{FileStamp, Options};
use crate::settings::Settings;
use crate::ui::theme;
use crate::viewer::folder::Folder;
use crate::viewer::loader::{Loaded, Loader};
use crate::viewer::playback::Playback;
use crate::viewer::texture::{AnimTexture, StillTextures};
use crate::viewer::view::View;

/// 后台任务（复制、粘贴、删除、保存）回报给界面
pub(crate) enum Notice {
    Toast(String),
    Appearance(u64, crate::settings::Appearance),
    Paste(u64, Paste),
    Saved(PathBuf, Result<Option<FileStamp>, String>),
    RotationSaved(Result<Option<FileStamp>, String>),
    Deleted { forever: bool, result: Result<(), String> },
    /// 另一个实例发来的「打开这个文件」
    Remote(crate::single::Request),
    /// 编辑模式：保存完成
    EditSaved(Box<edit::SaveDone>),
    EditCopied(Result<(), String>),
}

pub(crate) enum Paste {
    File(PathBuf),
    Image(Box<crate::decode::Decoded>),
    Selection(std::sync::Arc<image::RgbaImage>),
    Failed(&'static str),
}

pub(crate) struct Current {
    pub path: PathBuf,
    /// 完整解码；预读的图在原图解完前是 None，先显示 preview
    pub loaded: Option<Loaded>,
    pub preview: Option<std::sync::Arc<crate::viewer::loader::Preview>>,
    pub since: Instant,
    /// 来自剪贴板（没有源文件，保存时走「另存为」）
    pub clipboard: bool,
}

pub(crate) enum Tex {
    None,
    Still(StillTextures),
    Anim { decoded: std::sync::Arc<crate::decode::Decoded>, tex: AnimTexture, frames: crate::viewer::animation::AnimationFrames },
}

/// 正在显示的图（新图解码完成前继续显示旧图）
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    /// 真有透明的像素（`decode::Info::translucent`）：无边框时窗口透出桌面
    pub translucent: bool,
}

/// 弹出确认框后继续做的事
pub(crate) enum After {
    Step(isize),
    Go(usize),
    Open(PathBuf, Option<edit::Tool>),
    Paste(Box<crate::decode::Decoded>),
    Close,
}

pub(crate) enum Dialog {
    Delete {
        path: PathBuf,
        forever: bool,
        dont_ask: bool,
    },
    SaveRotation {
        after: After,
    },
    /// 首次启动：设为默认看图软件？（Windows 文件关联）
    #[cfg(windows)]
    AskDefault,
    /// 编辑有未保存的修改：保存 / 不保存 / 取消；after = 之后做的事
    ExitEdit {
        after: Option<After>,
    },
    /// 第一次覆盖原图
    Overwrite {
        then: edit::SaveThen,
        dont_ask: bool,
    },
    /// 粘贴的图比画布大
    ExpandCanvas {
        image: std::sync::Arc<image::RgbaImage>,
    },
}

pub struct App {
    pub(crate) settings: Settings,
    /// 上次读进来或存过的设置：存的时候只写和它不一样的项（多窗口时别的窗口存过的照留）
    saved_settings: Settings,
    /// 失焦后再回来才读外观。旧请求晚于新请求或本地保存时丢弃。
    lost_focus: bool,
    appearance_epoch: u64,
    /// 在接收别的实例转来的图片（单窗口模式）
    serving: bool,
    pub(crate) loader: Loader,
    pub(crate) thumbnails: crate::viewer::thumbnails::Thumbnails,
    pub(crate) thumbnail_ui: thumbnails::StripState,
    reduced: reduced::Preview,
    pub(crate) folder: Folder,
    pub(crate) cur: Option<Current>,
    pub(crate) view: View,
    pub(crate) tex: Tex,
    /// 放大看 SVG 时按屏幕重画的那块
    pub(crate) sharp_svg: crate::viewer::svg::SharpSvg,
    pub(crate) shown: Option<Shown>,
    pub(crate) wheel_acc: f32,
    pub(crate) play: Option<Playback>,
    pub(crate) pending_reset: bool,
    pub(crate) toast: Option<(String, Instant)>,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) tx: Sender<Notice>,
    rx: Receiver<Notice>,
    pub(crate) fling: egui::Vec2,
    pub(crate) canvas: egui::Rect,
    /// 上一次画画布时的缩放比例（物理像素 / 逻辑像素）
    pub(crate) canvas_ppp: f32,
    /// 换到缩放不同的屏时按它算缩放：(缩放折成逻辑点, 那时的缩放)
    pub(crate) dpi_zoom: Option<(f32, f32)>,
    pub(crate) fullscreen: bool,
    pub(crate) allow_close: bool,
    exports: Vec<PathBuf>,
    close_after_exports: bool,
    export_error: Option<String>,
    pub(crate) paste_seq: u32,
    /// 粘贴解码可能晚于切图、进出编辑或下一次粘贴。只接受当前请求的结果。
    paste_epoch: u64,
    titlebar_dark: Option<bool>,
    title: String,
    pub(crate) first_paint_logged: bool,
    /// 已经运行的界面帧数（第二帧开始时第一帧已经画到窗口上）
    frames: u32,
    script: crate::devtools::Script,
    frame_profile: Option<crate::devtools::FrameProfile>,
    pub(crate) ctx: egui::Context,
    /// 浮动工具栏上一帧是否显示（它的弹出菜单开着时不收起）
    pub(crate) bar_shown: bool,
    /// 画布的右键菜单开着（浮动工具栏、左右按钮不出来，免得盖住菜单）
    pub(crate) menu_open: bool,
    /// 窗口现在有没有系统标题栏、是不是置顶（和设置不一样时 `sync_frame` 去改）
    decorated: bool,
    on_top: bool,
    /// 无边框时的细标题栏上一帧是否显示
    titlebar_shown: bool,
    /// 这次按下已经交给系统移动 / 改大小窗口：松开之前画布不再处理拖动、点击
    window_op: bool,
    /// 这一帧图片透明的地方透出桌面（无边框看有透明像素的图）：画布不画背景，窗口循环清成透明色
    pub(crate) see_through: bool,
    #[cfg(windows)]
    native_frame: Option<(crate::platform::windows::WindowFrame, bool)>,
    /// 窗口能不能透出桌面（窗口循环建画法时填）
    pub(crate) see_through_avail: frameless::SeeThrough,
    /// 「重新打开后才透出桌面」提示过了
    see_through_hint: bool,
    /// 无边框时窗口包着图片：这一帧要的窗口位置和大小（物理像素），窗口循环画完后去改
    #[cfg_attr(not(windows), allow(dead_code))]
    window_rect: Option<frameless::WindowMove>,
    /// 无边框的小窗口为了菜单、对话框、图片信息临时变大着（只有 Windows）
    pub(crate) grown: Option<frameless::Grown>,
    /// 这一帧图片那块在窗口里的位置（点）：窗口变大着时画布只占这块，其余透明
    pub(crate) grown_box: Option<egui::Rect>,
    /// 右键按下了、窗口要先变大：下一帧再打开菜单
    pub(crate) menu_pending: bool,
    /// 右键按在哪（离图片左上角多远，点）；菜单最近一次量出来的大小（点）
    pub(crate) menu_at: Option<egui::Vec2>,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) menu_size: egui::Vec2,
    /// 缩放比例提示：最后一次缩放的时间
    pub(crate) zoom_osd: Option<Instant>,
    /// 单独的设置窗口要到最前面（再按 Ctrl+, 时）；建不起来时退回画在图片窗口里
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) settings_focus: bool,
    pub(crate) settings_window_failed: bool,
    /// 窗口包着图片时「适应窗口」按的大小（工作区的九成，点）
    hug_area: Option<egui::Vec2>,
    /// 上一帧包着的是哪张图（换图时窗口按中心缩放，不按鼠标）
    #[cfg_attr(not(windows), allow(dead_code))]
    hug_image: Option<std::path::PathBuf>,
    /// 窗口最后一次包着图片时是哪张图、什么缩放（从编辑、最大化等回来时接着用）
    #[cfg_attr(not(windows), allow(dead_code))]
    hug_zoom: Option<(std::path::PathBuf, f32)>,
    /// 工具栏放在图片下面的小窗口里（无边框、窗口比工具栏窄时）
    pub(crate) docked: bool,
    /// 每种工具栏（`bar_kind`）上一次画出来的宽度（点），没画过时按本机量的值
    pub(crate) toolbar_w: [f32; 4],
    /// 鼠标在小窗口上 / 上次离开它的时间 / 它的弹出菜单开着（窗口循环告诉界面）
    pub(crate) dock_hover: bool,
    pub(crate) dock_seen: Option<Instant>,
    pub(crate) dock_popup: bool,
    /// 按住翻页
    pub(crate) flip: flip::Flip,
    /// 设置窗口开着时是哪一页
    pub(crate) settings_page: Option<settings_ui::Page>,
    settings_color: Option<settings_ui::ColorTarget>,
    shortcut_ui: shortcut_ui::ShortcutUi,
    pub(crate) info_open: bool,
    pub(crate) info: Option<info::InfoCache>,
    pub(crate) show_gps: bool,
    pub(crate) rename: Option<info::Rename>,
    /// 监听当前文件夹
    pub(crate) watch: Option<crate::viewer::watch::Watch>,
    pub(crate) watch_dir: Option<PathBuf>,
    /// 刚由本程序保存或改名的文件（文件夹监听不再重复载入）
    self_saved: Vec<(PathBuf, FileStamp, Instant)>,
    /// 编辑模式（None = 查看）
    pub(crate) editor: Option<Box<edit::Editor>>,
    /// 图片载入后进入编辑（`--edit`、`--mosaic`、资源管理器右键）
    pub(crate) pending_edit: Option<edit::Tool>,
    /// 正在保存或有编辑对话框时，等当前操作结束再处理最近一次外部打开请求。
    pending_open: Option<crate::single::Request>,
    rotation_save: Option<actions::RotationSave>,
    deleting: Option<PathBuf>,
    /// 新图片载入：窗口适应图片大小（设置里开了时）
    pub(crate) pending_window_fit: bool,
    /// 缩放比例输入框里的文字
    pub(crate) zoom_text: String,
    /// 比例菜单刚打开：下一帧把光标放进输入框
    pub(crate) zoom_focus: bool,
    /// 省电模式：连续画面的帧率上限
    pacer: pacing::Pacer,
    /// 当前图要了原图（放大、编辑、复制要用），还没放掉
    pub(crate) full_requested: bool,
    /// 回到适应窗口、可以换回缩略图的时刻（停够一会儿再放掉原图）
    pub(crate) settle_since: Option<Instant>,
    /// 只显示着缩略图时点的复制 / 另存为 / 设为背景：原图解完再做
    pub(crate) pending_action: Option<PendingAction>,
    /// 打印对话框（开着时）
    #[cfg(windows)]
    pub(crate) print: Option<Box<print_ui::PrintDialog>>,
    /// 本次运行里「打印机属性」改过的设置（按打印机）
    #[cfg(windows)]
    pub(crate) print_devmodes: std::collections::HashMap<String, crate::platform::print::DevMode>,
    /// 主窗口句柄（驱动对话框的 owner）
    #[cfg(windows)]
    pub(crate) hwnd: Option<isize>,
}

/// 要原图像素的操作（只显示着缩略图时先解码）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PendingAction {
    Copy,
    SaveAs,
    Wallpaper,
}

pub type RunResult = Result<(), Box<dyn std::error::Error>>;

pub fn run() -> RunResult {
    crate::logger::init();
    let args = crate::cli::parse(std::env::args_os().skip(1));
    let settings = Settings::load();
    crate::i18n::set_language(settings.language);
    crate::startup::install_panic_hook();
    #[cfg(windows)]
    crate::startup::crash::install();
    if args.diagnostics {
        let result = args.path.as_deref().ok_or_else(|| std::io::Error::other("--diagnostics requires an output file"))
            .and_then(crate::devtools::write_diagnostics);
        return result.map_err(Into::into);
    }
    // 给安装程序用：注册 / 删除文件关联后退出
    #[cfg(windows)]
    if args.register || args.unregister {
        if args.unregister {
            crate::platform::assoc::unregister();
        } else if let Err(e) = crate::platform::assoc::register(&settings.assoc_exts) {
            log::warn!("注册文件关联失败：{e}");
            return Err(std::io::Error::other(format!("File association registration failed: {e}")).into());
        }
        return Ok(());
    }
    // 单实例：交给已经开着的窗口。先占「在运行」的标记：已经有别的实例（开着或正在启动，比如资源管理器里多选回车）时，
    // 等它开好管道再交给它，不自己再开一个窗口
    if settings.single_instance {
        let another = crate::single::claim_running();
        if let Some(p) = &args.path
            && crate::single::send(&crate::single::request(p, args.edit, args.mosaic), if another { crate::single::WAIT } else { std::time::Duration::ZERO })
        {
            return Ok(());
        }
    }
    // 另一个实例正在启动、没有接收转发（卡住了）时先等它，卡住就判失败、换接口
    let mut guard = crate::startup::Guard::load();
    // 先开始解码第一张图，与创建窗口、初始化显卡同时进行
    let mut loader = Loader::new(2, decode_options(&settings), settings.cache_mb as usize * 1048576);
    if let Some(p) = &args.path {
        loader.request(p);
    }
    let parts = Some((settings, loader, args));
    #[cfg(windows)]
    return run_windows(parts, &mut guard);
    #[cfg(not(windows))]
    return run_eframe(parts, &mut guard);
}

/// Windows：自己的窗口循环 + Direct3D 11（硬件不行用 WARP）。驱动在建设备时崩溃 / 卡住由 Guard 记下，下次先用 WARP
#[cfg(windows)]
fn run_windows(mut parts: Option<(Settings, Loader, crate::cli::Args)>, guard: &mut crate::startup::Guard) -> RunResult {
    let renderers = match crate::gpu::forced() {
        Some(name) => vec![name],
        None => crate::startup::order(crate::gpu::preferred(), guard.failed()),
    };
    let Some((settings, ..)) = parts.as_ref() else { return Ok(()) };
    let place = host::Place {
        centered: settings.window.pos.is_none(),
        // 多窗口：和别的 LiteView 窗口错开（最大化的本来就叠在一起）
        cascade: !settings.single_instance && !settings.window.maximized,
    };
    let builder = viewport(settings);
    log::info!("启动 {:.0} ms：创建窗口", crate::platform::ms_since_process_start());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| host::run(builder, place, renderers, guard, |ctx| create(&mut parts, ctx))));
    let created = parts.is_none();
    let error = match result {
        Ok(host::Outcome::Closed) => return Ok(()),
        Ok(host::Outcome::NoRenderer(e)) => {
            let e = if e.is_empty() { crate::i18n::tr().gpu_no_adapter.to_owned() } else { e };
            guard.gave_up(&e);
            crate::startup::fatal_dialog(&e);
            return Err(std::io::Error::other(e).into());
        }
        Ok(host::Outcome::Failed(e)) => e,
        Err(payload) => {
            let text = crate::startup::last_panic(payload.as_ref());
            // 界面建好之后的 panic：换接口解决不了，提示后照常退出
            crate::startup::record_exit(&text, !created);
            crate::startup::fatal_dialog(&text);
            std::panic::resume_unwind(payload);
        }
    };
    log::warn!("运行中出错：{error}");
    crate::startup::append_error_log(&error);
    crate::startup::record_exit(&error, !crate::startup::confirmed());
    crate::startup::fatal_dialog(&error);
    Err(std::io::Error::other(error).into())
}

/// 其它系统：eframe + wgpu。窗口还没显示时显卡接口失败（返回错误或 panic）：换下一个接口在本进程重试
#[cfg(not(windows))]
fn run_eframe(mut parts: Option<(Settings, Loader, crate::cli::Args)>, guard: &mut crate::startup::Guard) -> RunResult {
    let names = match crate::gpu::forced() {
        Some(_) => vec!["WGPU_BACKEND"],
        None => crate::startup::order(crate::gpu::preferred(), guard.failed()),
    };
    let mut last_error = None;
    for name in names {
        // 先记下再枚举：隐式层 / 驱动在枚举时就崩溃，下次也能跳过这个接口
        guard.begin(name);
        if crate::gpu::forced().is_none() && !crate::gpu::has_adapter(name) {
            continue;
        }
        let Some((settings, ..)) = parts.as_ref() else { break };
        let options = eframe::NativeOptions {
            viewport: viewport(settings),
            centered: settings.window.pos.is_none(),
            wgpu_options: crate::gpu::configuration(name),
            ..Default::default()
        };
        log::info!("启动 {:.0} ms：创建窗口", crate::platform::ms_since_process_start());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            eframe::run_native("LiteView", options, Box::new(|cc| Ok(Box::new(EframeApp(create(&mut parts, &cc.egui_ctx))) as Box<dyn eframe::App>)))
        }));
        let created = parts.is_none();
        let error = match result {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(e)) => e.to_string(),
            Err(payload) => {
                let text = crate::startup::last_panic(payload.as_ref());
                if created {
                    // 界面建好之后的 panic：换接口解决不了，提示后照常退出
                    crate::startup::record_exit(&text, false);
                    crate::startup::fatal_dialog(&text);
                    std::panic::resume_unwind(payload);
                }
                text
            }
        };
        log::warn!("用 {name} 启动失败：{error}");
        crate::startup::append_error_log(&format!("{name}: {error}"));
        if created {
            crate::startup::record_exit(&error, !crate::startup::confirmed());
            crate::startup::fatal_dialog(&error);
            return Err(std::io::Error::other(error).into());
        }
        guard.fail(name, &error);
        last_error = Some(error);
    }
    let error = last_error.unwrap_or_else(|| crate::i18n::tr().gpu_no_adapter.to_owned());
    guard.gave_up(&error);
    crate::startup::fatal_dialog(&error);
    Err(std::io::Error::other(error).into())
}

fn viewport(settings: &Settings) -> egui::ViewportBuilder {
    let w = settings.window;
    let decorated = !(frameless::SUPPORTED && w.borderless);
    let mut vp = egui::ViewportBuilder::default()
        .with_title(crate::i18n::tr().app_name)
        .with_inner_size(w.size.unwrap_or([1100.0, 720.0]))
        .with_min_inner_size(frameless::min_inner_size(decorated))
        .with_drag_and_drop(true)
        .with_maximized(w.maximized)
        .with_decorations(decorated)
        .with_window_level(if w.always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal })
        .with_icon(app_icon());
    if let Some(pos) = w.pos {
        vp = vp.with_position(pos);
    }
    vp
}

/// 显卡和窗口都准备好之后建界面（每次启动只会成功一次；之前失败的尝试不会走到这里）
fn create(parts: &mut Option<(Settings, Loader, crate::cli::Args)>, ctx: &egui::Context) -> App {
    let (settings, loader, args) = parts.take().expect("app parts are taken once");
    no_ui_zoom_keys(ctx);
    crate::ui::fonts::install(ctx);
    theme::set_accent(settings.accent.or_else(crate::platform::system_accent));
    theme::install(ctx);
    ctx.set_theme(match settings.theme {
        crate::settings::ThemeMode::System => egui::ThemePreference::System,
        crate::settings::ThemeMode::Light => egui::ThemePreference::Light,
        crate::settings::ThemeMode::Dark => egui::ThemePreference::Dark,
    });
    loader.set_context(ctx.clone());
    App::new(settings, loader, args, ctx)
}

/// Ctrl+= / Ctrl+- / Ctrl+0 只缩放图片：设置、对话框、改名框里我们不处理这几个键时，egui 会拿去缩放整个界面
/// （界面大小跟着系统的显示缩放）
fn no_ui_zoom_keys(ctx: &egui::Context) {
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

/// 命令行 / 另一个实例要求打开后进入的工具
fn edit_tool(edit: bool, mosaic: bool) -> Option<edit::Tool> {
    if mosaic {
        Some(edit::Tool::Redact)
    } else if edit {
        Some(edit::Tool::Select)
    } else {
        None
    }
}

pub(crate) fn decode_options(s: &Settings) -> Options {
    Options { anim_cache: s.anim_cache_mb as usize * 1048576, ..Options::default() }
}

fn app_icon() -> egui::IconData {
    let img = crate::ui::icons::app_icon_rgba(64);
    egui::IconData { rgba: img, width: 64, height: 64 }
}

impl App {
    fn new(settings: Settings, loader: Loader, args: crate::cli::Args, ctx: &egui::Context) -> Self {
        let (tx, rx) = channel();
        let window = settings.window;
        let mut app = Self {
            saved_settings: settings.clone(),
            lost_focus: false,
            appearance_epoch: 0,
            serving: false,
            settings,
            loader,
            thumbnails: Default::default(),
            reduced: Default::default(),
            thumbnail_ui: Default::default(),
            folder: Folder::empty(),
            cur: None,
            view: View::default(),
            tex: Tex::None,
            sharp_svg: Default::default(),
            shown: None,
            wheel_acc: 0.0,
            play: None,
            pending_reset: false,
            toast: None,
            dialog: None,
            tx,
            rx,
            fling: egui::Vec2::ZERO,
            canvas: egui::Rect::NOTHING,
            canvas_ppp: 0.0,
            dpi_zoom: None,
            fullscreen: false,
            allow_close: false,
            exports: Vec::new(),
            close_after_exports: false,
            export_error: None,
            paste_seq: 0,
            paste_epoch: 0,
            titlebar_dark: None,
            title: String::new(),
            first_paint_logged: false,
            frames: 0,
            script: crate::devtools::Script::from_env(),
            frame_profile: crate::devtools::FrameProfile::from_env(),
            ctx: ctx.clone(),
            bar_shown: false,
            menu_open: false,
            decorated: !(frameless::SUPPORTED && window.borderless),
            on_top: window.always_on_top,
            titlebar_shown: false,
            window_op: false,
            see_through: false,
            #[cfg(windows)]
            native_frame: None,
            see_through_avail: Default::default(),
            see_through_hint: false,
            grown: None,
            grown_box: None,
            menu_pending: false,
            menu_at: None,
            menu_size: egui::vec2(280.0, 560.0),
            zoom_osd: None,
            settings_focus: false,
            settings_window_failed: false,
            window_rect: None,
            hug_area: None,
            hug_image: None,
            hug_zoom: None,
            docked: false,
            toolbar_w: [512.0, 600.0, 580.0, 600.0],
            dock_hover: false,
            dock_seen: None,
            dock_popup: false,
            flip: Default::default(),
            settings_page: None,
            settings_color: None,
            shortcut_ui: Default::default(),
            info_open: false,
            info: None,
            show_gps: false,
            rename: None,
            watch: None,
            watch_dir: None,
            self_saved: Vec::new(),
            editor: None,
            pending_edit: None,
            pending_open: None,
            rotation_save: None,
            deleting: None,
            pending_window_fit: false,
            zoom_text: String::new(),
            zoom_focus: false,
            pacer: Default::default(),
            full_requested: false,
            settle_since: None,
            pending_action: None,
            #[cfg(windows)]
            print: None,
            #[cfg(windows)]
            print_devmodes: Default::default(),
            #[cfg(windows)]
            hwnd: None,
        };
        if let Some(p) = args.path {
            app.open_with_tool(p, edit_tool(args.edit, args.mosaic), ctx);
        }
        // 首次启动询问一次是否设为默认看图软件
        #[cfg(windows)]
        if app.settings.ask_default_app && !crate::platform::assoc::is_registered() {
            app.dialog = Some(Dialog::AskDefault);
        }
        app
    }

    /// 第二帧开始时第一帧已经画到窗口上：确认这次启动成功，再接收其它实例转来的图片。
    /// 第一帧卡在驱动里时不开管道，之后双击图片会另开一个进程（按启动记录换接口），不会被卡住的进程吞掉。
    fn track_startup(&mut self, ctx: &egui::Context) {
        self.frames = self.frames.saturating_add(1);
        match self.frames {
            1 => ctx.request_repaint(),
            2 => {
                crate::startup::confirm();
                // 「在运行」的标记启动时已经占了
                if self.settings.single_instance {
                    self.serve_others(ctx, false);
                }
            }
            _ => {}
        }
    }

    /// 接收别的实例转来的图片。claim：运行中从多窗口换回单窗口时，没有别的窗口在接收才由这个窗口接收
    pub(crate) fn serve_others(&mut self, ctx: &egui::Context, claim: bool) {
        if self.serving || (claim && !crate::single::claim_if_free()) {
            return;
        }
        self.serving = true;
        let (tx, ctx2) = (self.tx.clone(), ctx.clone());
        crate::single::serve(move |r| {
            let _ = tx.send(Notice::Remote(r));
            ctx2.request_repaint();
        });
    }

    /// 存设置：只写这个窗口改过的项
    pub(crate) fn save_settings(&mut self) {
        self.appearance_epoch += 1;
        self.settings.save(&self.saved_settings);
        self.saved_settings = self.settings.clone();
    }

    fn poll_notices(&mut self, ctx: &egui::Context) {
        while let Ok(n) = self.rx.try_recv() {
            match n {
                Notice::Toast(t) => self.show_toast(t),
                Notice::Appearance(epoch, appearance) => {
                    if epoch == self.appearance_epoch && !self.lost_focus && !self.settings.single_instance && self.settings_page.is_none() {
                        let before = self.settings.clone();
                        appearance.sync(&mut self.settings, &mut self.saved_settings);
                        if self.settings != before {
                            self.apply_settings(ctx, &before);
                            ctx.request_repaint();
                        }
                    }
                }
                Notice::Paste(epoch, paste) => {
                    if epoch != self.paste_epoch || self.modal_open() {
                        continue;
                    }
                    match paste {
                        Paste::File(path) => self.open_path(path, ctx),
                        Paste::Image(image) => self.paste_or_prompt(image),
                        Paste::Selection(image) => self.with_editor(|app, ed| {
                            if !ed.busy() && ed.resize.is_none() && ed.save_options.is_none() {
                                app.edit_paste_image(ed, image);
                            }
                        }),
                        Paste::Failed(message) => self.show_toast(message.to_owned()),
                    }
                }
                Notice::Remote(r) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    self.pending_open = Some(r);
                }
                Notice::EditSaved(done) => self.with_editor(|app, ed| app.edit_saved(ed, *done)),
                Notice::EditCopied(result) => self.with_editor(|app, ed| app.edit_copied(ed, result)),
                Notice::RotationSaved(result) => self.rotation_saved(result),
                Notice::Deleted { forever, result } => self.delete_finished(forever, result),
                Notice::Saved(path, result) => self.export_finished(path, result),
            }
        }
        if self.pending_open.is_none() || self.rotation_save.is_some() || self.printing() || self.settings_modal()
            || self.dialog.as_ref().is_some_and(|d| !matches!(d, Dialog::Delete { .. }))
            || self.editor.as_ref().is_some_and(|ed| ed.busy() || ed.resize.is_some() || ed.save_options.is_some())
        {
            return;
        }
        if let Some(r) = self.pending_open.take() {
            let tool = edit_tool(r.edit, r.mosaic);
            if self.editor.is_some() {
                self.with_editor(|app, ed| app.edit_request_exit(ed, Some(After::Open(r.path, tool))));
            } else {
                self.open_with_tool(r.path, tool, ctx);
            }
        }
    }

    pub(crate) fn show_toast(&mut self, text: impl Into<String>) {
        let text = text.into();
        // 相同消息延长显示，避免重复翻图时从透明状态重新淡入。
        self.toast = Some((text, Instant::now()));
    }

    /// `--edit` / `--mosaic`：图片载入后进入编辑；打不开就算了
    fn start_pending_edit(&mut self) {
        let Some(tool) = self.pending_edit else { return };
        if self.editor.is_some() || self.dialog.is_some() || self.rotation_save.is_some() {
            return;
        }
        match self.cur.as_ref().and_then(|c| c.loaded.as_ref()) {
            Some(Ok(_)) => {
                self.pending_edit = None;
                self.enter_edit(tool);
            }
            Some(Err(_)) => self.pending_edit = None,
            None if self.cur.is_none() => self.pending_edit = None,
            // 只显示着缩略图：要原图
            None => self.want_full(),
        }
    }

    /// 复制、另存为、设为桌面背景等原图解完再做（只显示着缩略图时点的）
    fn start_pending_action(&mut self) {
        let Some(action) = self.pending_action else { return };
        if self.editor.is_some() || self.dialog.is_some() {
            return;
        }
        match self.cur.as_ref().and_then(|c| c.loaded.as_ref()) {
            Some(Ok(_)) => {
                self.pending_action = None;
                match action {
                    PendingAction::Copy => self.copy_image(),
                    PendingAction::SaveAs => self.save_as(),
                    PendingAction::Wallpaper => self.set_wallpaper(),
                }
            }
            Some(Err(_)) => self.pending_action = None,
            None if self.cur.is_none() => self.pending_action = None,
            None => self.want_full(),
        }
    }

    fn update_window(&mut self, ctx: &egui::Context, hwnd: Option<isize>) {
        let t = crate::i18n::tr();
        // 编辑中有未保存的修改时文件名前加 *
        let star = if self.editor.as_ref().is_some_and(|e| e.modified()) { "*" } else { "" };
        let title = match &self.cur {
            Some(c) if c.clipboard => format!("{star}{} - {}", t.clipboard_image, t.app_name),
            Some(c) => format!("{star}{} - {}", crate::natsort::file_name(&c.path), t.app_name),
            None => t.app_name.to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        let dark = ctx.theme() == egui::Theme::Dark;
        if self.titlebar_dark != Some(dark) {
            self.titlebar_dark = Some(dark);
            style_titlebar(hwnd, theme::palette(ctx));
        }
        let scale = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0);
        window_icon(hwnd, scale);
        // 「窗口适应图片大小」：按图片的原始大小（不超过屏幕的九成）改窗口大小
        if std::mem::take(&mut self.pending_window_fit)
            && let Some(s) = self.shown
        {
            let (maximized, full, monitor) =
                ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false), i.viewport().monitor_size));
            // 无边框时由它自己的窗口大小选项决定，不用普通窗口的「窗口适应图片大小」
            if !maximized && !full && !self.frameless() {
                let size = self.view.shown_size(s.width, s.height) / ctx.pixels_per_point();
                let max = monitor.map_or(egui::vec2(1600.0, 1000.0), |m| m * 0.9);
                let want = size.min(max).max(egui::vec2(520.0, 360.0));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
            }
        }
        ctx.input(|i| self.record_viewport(i.viewport()));
    }

    pub(crate) fn record_viewport(&mut self, vp: &egui::ViewportInfo) {
        self.fullscreen = vp.fullscreen.unwrap_or(false);
        let maximized = vp.maximized.unwrap_or(false);
        self.settings.window.maximized = maximized;
        if !maximized && !self.fullscreen && self.grown.is_none() {
            if let Some(r) = vp.outer_rect {
                self.settings.window.pos = Some([r.min.x, r.min.y]);
            }
            if let Some(r) = vp.inner_rect {
                self.settings.window.size = Some([r.width(), r.height()]);
            }
        }
    }
}

/// 有弹出菜单开着：egui 记着开着的（上一帧开着、还没关），或这一帧已经画出来的。
/// 只看 `ctx.any_popup_open()` 不够：它只算这一帧已经画过的，在工具栏画出来之前问，工具栏上开着的比例、
/// 播放速度菜单都算没开（鼠标往上移进菜单，工具栏就收起、菜单跟着没了；按 Esc 关菜单却关了程序）
pub(crate) fn popup_open(ctx: &egui::Context) -> bool {
    ctx.any_popup_open() || egui::Popup::is_any_open(ctx)
}

/// 窗口所在显示器的刷新率（只有 Windows 取得到）
#[allow(unused_variables)]
fn refresh_hz(hwnd: Option<isize>) -> Option<f32> {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        return crate::platform::windows::refresh_hz(h);
    }
    None
}

/// Windows 标题栏 / 任务栏图标按显示器缩放画准确尺寸（其它系统用启动时设的 64 px 图标）
#[allow(unused_variables)]
pub(crate) fn window_icon(hwnd: Option<isize>, scale: f32) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        crate::platform::windows::ensure_window_icon(h, scale, crate::ui::icons::app_icon_rgba);
    }
}

#[allow(unused_variables)]
pub(crate) fn style_titlebar(hwnd: Option<isize>, p: &theme::Palette) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        let c = p.canvas.to_array();
        let t = p.text.to_array();
        crate::platform::windows::style_titlebar(h, p.dark, [c[0], c[1], c[2]], [t[0], t[1], t[2]]);
    }
}

/// eframe 的外壳（Windows 以外）
#[cfg(not(windows))]
struct EframeApp(App);

#[cfg(not(windows))]
impl eframe::App for EframeApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.0.inject_input(ctx, raw);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.frame(ui, None, true);
    }

    fn on_exit(&mut self) {
        self.0.exit();
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.0.background()
    }
}

impl App {
    /// 每帧交给 egui 之前（开发脚本注入输入）
    pub(crate) fn inject_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        for event in &raw.events {
            if let egui::Event::WindowFocused(focused) = event {
                if !focused {
                    self.lost_focus = true;
                } else if std::mem::take(&mut self.lost_focus) && !self.settings.single_instance && self.settings_page.is_none() {
                    self.appearance_epoch += 1;
                    let epoch = self.appearance_epoch;
                    self.spawn(move || crate::settings::Appearance::read().map(|look| Notice::Appearance(epoch, look)));
                }
            }
        }
        self.script.inject(ctx, raw, self.cur.as_ref().filter(|c| !c.clipboard).map(|c| c.path.as_path()));
    }

    /// 开发脚本要的设置窗口截图（窗口循环取走、截下来存）
    #[cfg(windows)]
    pub(crate) fn take_settings_shot(&mut self) -> Option<String> {
        self.script.settings_shot.take()
    }

    /// 开发脚本要的浮动工具栏小窗口截图（窗口循环取走、截下来存）
    #[cfg(windows)]
    pub(crate) fn dock_shot(&mut self) -> &mut Option<String> {
        &mut self.script.dock_shot
    }

    #[cfg(windows)]
    pub(crate) fn settings_shot_pending(&self) -> bool {
        self.script.settings_shot.is_some()
    }

    /// 一帧界面。hwnd：Windows 的窗口句柄（标题栏颜色、图标、刷新率用）；pace：是否按省电帧率限制休眠（WM_SIZE 同步改大小时不睡）
    pub(crate) fn frame(&mut self, ui: &mut egui::Ui, hwnd: Option<isize>, pace: bool) {
        let profile_start = self.frame_profile.as_ref().map(|_| Instant::now());
        let ctx = ui.ctx().clone();
        #[cfg(windows)]
        {
            self.hwnd = hwnd;
            self.sync_grown_box(&ctx);
        }
        self.track_startup(&ctx);
        // 编辑时不透出桌面（画布那里才会改成 true）
        self.see_through = false;
        if self.editor.is_none() {
            self.update_target(ui);
        }
        // 先拦截关闭，避免同一帧收到导出失败后直接退出。
        let closing = ctx.input(|i| i.viewport().close_requested());
        let waiting = closing && self.defer_close_for_exports(&ctx);
        self.poll_notices(&ctx);
        self.poll_loader(&ctx);
        self.poll_watch(&ctx);
        self.update_window(&ctx, hwnd);
        self.sync_frame(&ctx);
        self.start_pending_edit();
        self.start_pending_action();
        self.thumbnails.set_allowed(self.loader.background_idle() && self.editor.is_none() && !self.modal_open());
        if !self.settings.thumbnail_strip {
            self.thumbnails.clear();
        } else if self.editor.is_some() {
            self.thumbnails.hide(&ctx);
        }
        self.thumbnails.poll(&ctx);
        self.reduced.poll(&ctx);
        if self.editor.is_some() {
            self.edit_frame(ui);
        } else {
            let info_was_open = self.info_open;
            self.canvas_ui(ui);
            self.resize_edges(&ctx);
            self.keyboard(&ctx);
            self.chrome(&ctx);
            self.info_panel(&ctx, info_was_open);
            self.titlebar(&ctx);
            self.flip_tick(&ctx);
            self.hug(&ctx);
        }
        self.zoom_osd_ui(&ctx);
        self.toast_ui(&ctx);
        self.dialogs(&ctx);
        self.settings_ui(&ctx);
        self.rename_ui(&ctx);
        #[cfg(windows)]
        self.print_ui(&ctx);
        if closing && !waiting && !self.defer_close_for_exports(&ctx) && !self.allow_close {
            if self.editor.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.dialog.is_none() {
                    self.with_editor(|app, ed| app.edit_request_exit(ed, Some(After::Close)));
                }
            } else if self.defer_for_rotation(After::Close) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        let load_state = match self.cur.as_ref().map(|c| (c.loaded.as_ref(), c.preview.is_some())) {
            Some((Some(Ok(_)), _) | (None, true)) => crate::devtools::LoadState::Shown,
            Some((Some(Err(_)), _)) => crate::devtools::LoadState::Error,
            _ => crate::devtools::LoadState::Pending,
        };
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.window_op = false;
        }
        // 这一帧的菜单、对话框都定下来了：小窗口放不下时变大，用完变回去
        #[cfg(windows)]
        {
            self.update_grow(&ctx);
            self.window_outline(ui);
        }
        self.script.after_frame(&ctx, self.first_paint_logged, load_state);
        if let (Some(profile), Some(start)) = (&mut self.frame_profile, profile_start) {
            profile.record(start);
        }
        if pace {
            self.pacer.pace(self.settings.frame_cap, || refresh_hz(hwnd));
        } else {
            self.pacer.reset();
        }
    }

    /// 等待所有另存为任务结束，再交给编辑和旋转的关闭确认。
    fn defer_close_for_exports(&mut self, ctx: &egui::Context) -> bool {
        if self.exports.is_empty() {
            return false;
        }
        self.close_after_exports = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        self.show_toast(crate::i18n::tr().saving);
        true
    }

    /// 窗口关闭：存设置
    pub(crate) fn exit(&mut self) {
        log::debug!("thumbnail stats {:?}", self.thumbnails.stats());
        if let Some(profile) = &self.frame_profile {
            profile.write(&self.thumbnails.stats());
        }
        log::debug!("退出：共画了 {} 帧", self.ctx.cumulative_frame_nr());
        self.save_settings();
    }

    /// 清屏颜色（gamma 空间）
    pub(crate) fn background(&self) -> [f32; 4] {
        let p = if self.titlebar_dark == Some(true) { &theme::DARK } else { &theme::LIGHT };
        let color = if self.editor.is_some() { p.canvas } else { self.viewer_background(p.canvas) };
        color.to_normalized_gamma_f32()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn opening_another_file_dismisses_stale_file_operations() {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { single_instance: false, ask_default_app: false, sort_explorer: false, ..Default::default() };
        let mut app = super::App::new(settings, super::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.open_path("original.png".into(), &ctx);
        app.request_delete(true);
        assert!(matches!(app.dialog, Some(super::Dialog::Delete { .. })));
        app.tx.send(super::Notice::Remote(crate::single::request(std::path::Path::new("second.png"), false, false))).unwrap();
        app.poll_notices(&ctx);
        assert!(app.dialog.is_none());
        assert_eq!(app.cur.as_ref().unwrap().path, std::path::Path::new("second.png"));
        app.start_rename();
        assert!(app.rename.is_some());
        app.tx.send(super::Notice::Remote(crate::single::request(std::path::Path::new("third.png"), true, false))).unwrap();
        app.poll_notices(&ctx);
        assert!(app.rename.is_none());
        assert_eq!(app.pending_edit, Some(super::edit::Tool::Select));
    }

    #[test]
    fn canceling_a_remote_open_cannot_start_edit_on_the_rotated_image() {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { single_instance: false, ask_default_app: false, sort_explorer: false, ..Default::default() };
        let mut app = super::App::new(settings, super::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.open_path("original.png".into(), &ctx);
        let image = crate::decode::from_rgba(image::RgbaImage::new(8, 5), "PNG");
        app.cur.as_mut().unwrap().loaded = Some(Ok(std::sync::Arc::new(image)));
        app.view.xf.rotate(true);
        app.tx.send(super::Notice::Remote(crate::single::request(std::path::Path::new("next.png"), false, true))).unwrap();
        app.poll_notices(&ctx);
        assert!(matches!(app.dialog, Some(super::Dialog::SaveRotation { .. })));
        app.dialog = None;
        app.start_pending_edit();
        assert!(app.editor.is_none());
        assert!(app.needs_rotation_prompt());
    }

    #[test]
    fn stale_appearance_cannot_override_newer_changes_or_an_open_settings_window() {
        use crate::settings::{Appearance, Settings, ThemeMode};
        let ctx = egui::Context::default();
        let settings = Settings { single_instance: false, ask_default_app: false, ..Default::default() };
        let mut app = super::App::new(settings.clone(), super::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let other = Settings { theme: ThemeMode::Dark, ..settings };
        let look: Appearance = serde_json::from_value(serde_json::to_value(other).unwrap()).unwrap();
        app.appearance_epoch = 2;
        app.tx.send(super::Notice::Appearance(1, look)).unwrap();
        app.poll_notices(&ctx);
        assert_eq!(app.settings.theme, ThemeMode::System);
        app.open_settings(None);
        app.tx.send(super::Notice::Appearance(2, look)).unwrap();
        app.poll_notices(&ctx);
        assert_eq!(app.settings.theme, ThemeMode::System);
        app.settings_page = None;
        app.tx.send(super::Notice::Appearance(2, look)).unwrap();
        app.poll_notices(&ctx);
        assert_eq!(app.settings.theme, ThemeMode::Dark);
        assert_eq!(app.saved_settings.theme, ThemeMode::Dark);
    }

    /// 按下 key（带 Ctrl / Cmd）后再画一帧，返回 egui 的整体界面缩放
    fn zoom_after(ctx: &egui::Context, key: egui::Key) -> f32 {
        let press = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        crate::ui::test_frame(ctx, egui::RawInput { events: vec![press], ..Default::default() }, |_| {});
        crate::ui::test_frame(ctx, egui::RawInput::default(), |_| {});
        ctx.zoom_factor()
    }

    #[test]
    fn ctrl_plus_minus_zero_do_not_zoom_the_whole_ui() {
        // 不关的话 egui 会拿这几个键缩放整个界面（设置、对话框有焦点时我们不处理它们）
        let plain = egui::Context::default();
        assert!(zoom_after(&plain, egui::Key::Equals) > 1.0);
        let ctx = egui::Context::default();
        super::no_ui_zoom_keys(&ctx);
        for key in [egui::Key::Equals, egui::Key::Plus, egui::Key::Minus, egui::Key::Num0] {
            assert_eq!(zoom_after(&ctx, key), 1.0, "{key:?}");
        }
    }

    /// 开着几个窗口时关掉多窗口：之后打开的图交给关掉它的这个窗口；已经有窗口在接收时，后关掉的窗口不抢
    /// （单元测试的管道和标记带进程号，碰不到正在运行的 LiteView）
    #[test]
    fn turning_multiple_windows_off_makes_this_window_take_the_next_images() {
        use std::time::{Duration, Instant};
        let ctx = egui::Context::default();
        let new_app = || {
            let s = crate::settings::Settings { single_instance: false, ask_default_app: false, ..Default::default() };
            super::App::new(s, crate::viewer::loader::Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx)
        };
        let switch_off = |app: &mut super::App| {
            let before = app.settings.clone();
            app.settings.single_instance = true;
            app.apply_settings(&ctx, &before);
        };
        let mut a = new_app();
        switch_off(&mut a);
        assert!(a.serving);
        let path = std::path::Path::new("/d/next.png");
        assert!(crate::single::send(&crate::single::request(path, false, false), Duration::from_secs(3)));
        let deadline = Instant::now() + Duration::from_secs(3);
        let got = loop {
            match a.rx.try_recv() {
                Ok(super::Notice::Remote(r)) => break Some(r.path),
                _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                _ => break None,
            }
        };
        assert_eq!(got.as_deref(), Some(path));
        let mut b = new_app();
        switch_off(&mut b);
        assert!(!b.serving, "the first window already takes the images");
    }
}
