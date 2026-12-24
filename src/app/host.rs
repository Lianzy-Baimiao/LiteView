//! Windows 的窗口循环：winit + egui-winit + 自己的 Direct3D 11 画法（`platform::d3d11`），不用 eframe / wgpu
//! （wgpu 的 Vulkan / DX12 光初始化就要约 100 MB）。照 eframe 0.36.2 单窗口的做法：画出第一帧才显示窗口、
//! 按 egui 的请求安排重绘、处理 ViewportCommand、读屏（AccessKit）、截图、改变大小时同步重画。

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{ViewportBuilder, ViewportId, ViewportInfo};
use egui_winit::winit;
use egui_winit::{ActionRequested, accesskit_winit};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

use super::App;
use crate::platform::d3d11::{Driver, Painter};

/// 最小化时连续重绘的间隔（看不见，只让逻辑往前走）
const HIDDEN_REPAINT: Duration = Duration::from_millis(100);
/// 多窗口时新窗口和别的窗口错开多少（点，约一个标题栏高）
const CASCADE_STEP: f64 = 32.0;

#[derive(Debug)]
pub enum UserEvent {
    RequestRepaint { when: Instant, pass: u64 },
    AccessKit(accesskit_winit::Event),
    /// 唤醒事件循环跑一次 about_to_wait（不触发主窗口重绘），供外置工具栏跟上纯移动后的主窗口
    Wake,
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(e: accesskit_winit::Event) -> Self {
        Self::AccessKit(e)
    }
}

pub enum Outcome {
    /// 正常关闭
    Closed,
    /// 窗口还没显示，所有画法都失败了（已记进 Guard）
    NoRenderer(String),
    /// 界面建好之后出错（显卡设备丢失等）
    Failed(String),
}

struct Running {
    window: Arc<Window>,
    painter: Painter,
    state: egui_winit::State,
    ctx: egui::Context,
    app: App,
    info: ViewportInfo,
    actions: Vec<ActionRequested>,
    screenshot: Option<egui::Event>,
    shown: bool,
    beginning: Instant,
    dock: Option<Dock>,
    /// 小窗口建不起来：不再试
    dock_failed: bool,
    /// 单独的设置窗口（开着设置时）
    settings_win: Option<SettingsWin>,
    /// 窗口为菜单、对话框临时变大 / 变回去：上一帧不拉伸、按比例放好了，等这一轮消息处理完再改窗口（画刷的改动先生效）
    held: Held,
    /// 窗口移动过但还没刷新记录的位置（纯移动时不重绘，拖动结束后或退出前补同步）
    moved: bool,
    /// 刚在 WM_SIZE（Resized）里同步画过这一尺寸：紧跟着因 CS_HREDRAW | CS_VREDRAW 来的冗余 WM_PAINT 不用重画
    resized_painted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    None,
    /// 画面已经按比例放好，还没改窗口
    Pending((i32, i32, i32, i32)),
    /// 窗口改了：按新大小画出一帧后回到拉伸铺满
    Applied,
}

/// 浮动工具栏的小窗口（无边框、窗口比工具栏还窄时放在图片下面）：没有标题栏，不进任务栏，点它不抢焦点，
/// 跟着图片窗口最小化。自己的 Direct3D 交换链和 egui（字体是同一份映射的文件），第一次要用时才建
struct Dock {
    window: Window,
    painter: Painter,
    state: egui_winit::State,
    ctx: egui::Context,
    hwnd: isize,
    /// 透明的（系统合成能用）：窗口一直是排版用的那么大，工具栏在里面留了边的地方，画出来的几块之外不算它的
    /// （窗口区域：看得见后面，点击也落到后面的窗口上）。不透明时窗口只有画出来的那么大，提示、弹出菜单让它往右、往下变大
    float: bool,
    /// 透明时：弹出菜单往上开（工具栏下面离屏幕底边太近）。工具栏放在排版区的底部，上面留给菜单
    up: bool,
    /// 工具栏在小窗口里的位置、小窗口的大小（物理像素），上次放的位置
    bar: (i32, i32, i32, i32),
    size: (i32, i32),
    rect: Option<(i32, i32, i32, i32)>,
    /// 透明时：这一帧画出来的几块（窗口坐标，物理像素），已经设成窗口区域的那几块
    parts: Vec<(i32, i32, i32, i32)>,
    region: Vec<(i32, i32, i32, i32)>,
    dirty: bool,
    next: Option<Instant>,
    /// 上一帧里有输入框有焦点（比例弹出菜单）。点输入框时系统一般会把这个小窗口放到最前面，按键直接到它这里；
    /// 图片窗口还在最前面时，图片窗口收到的按键转给它
    typing: bool,
    /// 点输入框时系统还是把它放到了最前面；从什么时候起它在最前面、却没有输入框有焦点（打完了）
    stray_since: Option<Instant>,
    release_at: Option<Instant>,
}

/// 小窗口里排版用的大小（点）：工具栏和它的弹出菜单都放得下。透明的小窗口就这么大，不透明的只有画出来的那么大
const DOCK_LAYOUT: egui::Vec2 = egui::vec2(900.0, 420.0);
/// 透明的小窗口里工具栏离排版区边上这么远（点）：弹出菜单、提示的阴影不被切掉
const DOCK_PAD: f32 = 16.0;
/// 小窗口离图片窗口的距离（物理像素）
const DOCK_GAP: i32 = 6;
/// 小窗口在最前面、却没有在打字这么久，就把最前面还给图片窗口
const DOCK_REFOCUS: std::time::Duration = std::time::Duration::from_millis(150);

impl Dock {
    fn new(event_loop: &ActiveEventLoop, owner: &Window, parent: &Painter, main: &egui::Context) -> Result<Self, String> {
        use winit::platform::windows::WindowAttributesExtWindows;
        let owner_hwnd = hwnd(owner).ok_or("no HWND")?;
        let pos = owner.outer_position().unwrap_or_default();
        // 能透明的窗口不能有 GDI 那层，建的时候就要定（和无边框的图片窗口一样）
        let composited = crate::platform::d3d11::composition_available();
        let attrs = Window::default_attributes()
            .with_title("")
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(false)
            .with_position(pos)
            .with_inner_size(winit::dpi::PhysicalSize::new(400u32, 60u32))
            .with_skip_taskbar(true)
            .with_undecorated_shadow(false)
            .with_no_redirection_bitmap(composited)
            .with_owner_window(owner_hwnd.0 as isize);
        let window = event_loop.create_window(attrs).map_err(|e| e.to_string())?;
        let h = hwnd(&window).ok_or("no HWND")?;
        crate::platform::windows::style_dock(h.0 as isize);
        let painter = parent.for_child(h, [400, 60], composited).map_err(|e| e.to_string())?;
        let float = painter.composited();
        if float {
            // 圆角、边线自己画，系统的那圈不要
            crate::platform::windows::WindowFrame::Transparent.apply(h.0 as isize);
        }
        let ctx = egui::Context::default();
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        crate::ui::fonts::install(&ctx);
        crate::ui::theme::install(&ctx);
        ctx.set_theme(main.theme());
        let state = egui_winit::State::new(ctx.clone(), ViewportId::ROOT, event_loop, Some(window.scale_factor() as f32), event_loop.system_theme(), Some(painter.max_texture_side));
        Ok(Self {
            window,
            painter,
            state,
            ctx,
            hwnd: h.0 as isize,
            float,
            up: false,
            bar: (0, 0, 0, 0),
            size: (0, 0),
            rect: None,
            parts: Vec::new(),
            region: Vec::new(),
            dirty: true,
            next: None,
            typing: false,
            stray_since: None,
            release_at: None,
        })
    }

    /// 画一帧；返回这一帧有没有鼠标 / 键盘输入（有的话图片窗口也要跟着重画）
    fn paint(&mut self, app: &mut App) -> Result<bool, String> {
        let mut raw = self.state.take_egui_input(&self.window);
        let input = !raw.events.is_empty();
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, DOCK_LAYOUT));
        self.ctx.set_theme(app.ctx.theme());
        let ctx = self.ctx.clone();
        let mut bar = egui::Rect::NOTHING;
        let float = self.float.then(|| match self.up {
            true => (egui::pos2(DOCK_PAD, DOCK_LAYOUT.y - DOCK_PAD), egui::Align2::LEFT_BOTTOM),
            false => (egui::pos2(DOCK_PAD, DOCK_PAD), egui::Align2::LEFT_TOP),
        });
        let out = self.ctx.run_ui(raw, |_| bar = app.dock_ui(&ctx, float));
        // 有输入框有焦点时 egui 给出输入法的位置
        self.typing = out.platform_output.ime.is_some();
        self.state.handle_platform_output(&self.window, out.platform_output);
        self.painter.queue_textures(out.textures_delta);
        let ppp = out.pixels_per_point;
        let px = |r: egui::Rect| ((r.min.x * ppp).floor() as i32, (r.min.y * ppp).floor() as i32, (r.max.x * ppp).ceil() as i32, (r.max.y * ppp).ceil() as i32);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, DOCK_LAYOUT);
        let drawn: Vec<egui::Rect> = out.shapes.iter().map(|s| s.shape.visual_bounding_rect().intersect(s.clip_rect).intersect(screen)).filter(|r| r.is_positive()).collect();
        self.bar = if bar.is_positive() { px(bar) } else { (0, 0, 0, 0) };
        if self.float {
            self.parts = super::frameless::dock_parts(drawn.iter().map(|r| px(*r)).collect());
            let full = px(screen);
            self.size = if self.parts.is_empty() { (0, 0) } else { (full.2, full.3) };
        } else {
            // 不透明：窗口从工具栏的左上角起，到画出来的最右、最下
            let used = drawn.iter().fold(egui::Rect::NOTHING, |a, b| a.union(*b));
            self.bar = (0, 0, self.bar.2, self.bar.3);
            self.size = if used.is_positive() { ((used.max.x * ppp).ceil() as i32, (used.max.y * ppp).ceil() as i32) } else { (0, 0) };
        }
        self.next = out.viewport_output.get(&ViewportId::ROOT).and_then(|v| Instant::now().checked_add(v.repaint_delay));
        if self.size.0 > 0 && self.size.1 > 0 {
            self.painter.resize([self.size.0 as u32, self.size.1 as u32]).map_err(|e| e.0)?;
            let prims = self.ctx.tessellate(out.shapes, ppp);
            let p = crate::ui::theme::palette(&self.ctx);
            let clear = if self.float { [0.0; 4] } else { p.floating.to_normalized_gamma_f32() };
            let shot = app.dock_shot().take();
            let image = self.painter.paint(clear, ppp, &prims, shot.is_some()).map_err(|e| e.0)?;
            if let (Some(path), Some(img)) = (shot, image) {
                crate::devtools::save_shot(&path, &img);
                log::info!("小窗口 {path}：透明 {}，菜单往上 {}，工具栏 {:?}，大小 {:?}，上次放在 {:?}，几块 {:?}", self.float, self.up, self.bar, self.size, self.rect, self.parts);
            }
        }
        self.dirty = false;
        Ok(input)
    }
}

/// 单独的设置窗口：有标题栏、能拖开、改大小，跟着图片窗口（owner：不进任务栏，在图片窗口上面，一起最小化）。
/// 自己的 Direct3D 交换链和 egui（字体是同一份映射的文件），打开设置时建，关掉就放掉，与主窗口共享 Direct3D 设备
struct SettingsWin {
    window: Window,
    painter: Painter,
    state: egui_winit::State,
    ctx: egui::Context,
    hwnd: isize,
    dirty: bool,
    next: Option<Instant>,
    shown: bool,
    title: String,
    /// 上次跟着图片窗口换主题时的深浅、强调色
    look: Option<(bool, Option<[u8; 3]>)>,
}

/// 设置窗口的大小（点）。宽 780：排序一行有五个选项（跟随资源管理器、文件名、修改时间、大小、类型），中英文都要放得下
const SETTINGS_SIZE: egui::Vec2 = egui::vec2(780.0, 500.0);
const SETTINGS_MIN: egui::Vec2 = egui::vec2(520.0, 360.0);

impl SettingsWin {
    fn new(event_loop: &ActiveEventLoop, owner: &Window, parent: &Painter, proxy: &EventLoopProxy<UserEvent>) -> Result<Self, String> {
        use winit::platform::windows::WindowAttributesExtWindows;
        let owner_hwnd = hwnd(owner).ok_or("no HWND")?;
        // 放在图片窗口中间，整个在它那块屏的工作区里
        let scale = owner.scale_factor() as f32;
        let (w, h) = ((SETTINGS_SIZE.x * scale).round() as i32, (SETTINGS_SIZE.y * scale).round() as i32);
        let o = owner.outer_position().unwrap_or_default();
        let os = owner.outer_size();
        let (mut x, mut y) = (o.x + os.width as i32 / 2 - w / 2, o.y + os.height as i32 / 2 - h / 2);
        if let Some(work) = crate::platform::windows::work_area(owner_hwnd.0 as isize) {
            x = x.clamp(work.0, (work.2 - w).max(work.0));
            y = y.clamp(work.1, (work.3 - h).max(work.1));
        }
        let title = settings_title();
        let attrs = Window::default_attributes()
            .with_title(title.clone())
            .with_visible(false)
            .with_position(winit::dpi::PhysicalPosition::new(x, y))
            .with_inner_size(winit::dpi::LogicalSize::new(SETTINGS_SIZE.x, SETTINGS_SIZE.y))
            .with_min_inner_size(winit::dpi::LogicalSize::new(SETTINGS_MIN.x, SETTINGS_MIN.y))
            .with_owner_window(owner_hwnd.0 as isize);
        let window = event_loop.create_window(attrs).map_err(|e| e.to_string())?;
        let h = hwnd(&window).ok_or("no HWND")?;
        let size = window.inner_size();
        let painter = parent.for_child(h, [size.width, size.height], false).map_err(|e| e.to_string())?;
        let ctx = egui::Context::default();
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        crate::ui::fonts::install(&ctx);
        crate::ui::theme::install(&ctx);
        let mut state = egui_winit::State::new(ctx.clone(), ViewportId::ROOT, event_loop, Some(window.scale_factor() as f32), event_loop.system_theme(), Some(painter.max_texture_side));
        state.init_accesskit(event_loop, &window, proxy.clone());
        Ok(Self { window, painter, state, ctx, hwnd: h.0 as isize, dirty: true, next: None, shown: false, title, look: None })
    }

    /// 画一帧；返回 true = 要关掉（按了 Esc）。immediate = WM_SIZE 同步改大小，不等垂直同步
    fn paint(&mut self, app: &mut App, immediate: bool) -> Result<bool, String> {
        // 跟着图片窗口的深浅色和强调色
        let main = app.ctx.clone();
        let look = (main.theme() == egui::Theme::Dark, app.settings.accent);
        if self.look != Some(look) {
            if self.look.is_some_and(|l| l.1 != look.1) {
                crate::ui::theme::install(&self.ctx);
            }
            self.ctx.set_theme(main.theme());
            super::style_titlebar(Some(self.hwnd), crate::ui::theme::palette(&main));
            self.look = Some(look);
        }
        let title = settings_title();
        if title != self.title {
            self.window.set_title(&title);
            self.title = title;
        }
        super::window_icon(Some(self.hwnd), self.window.scale_factor() as f32);
        let raw = self.state.take_egui_input(&self.window);
        let ctx = self.ctx.clone();
        let mut close = false;
        let out = self.ctx.run_ui(raw, |_| close = app.settings_window_ui(&ctx));
        self.state.handle_platform_output(&self.window, out.platform_output);
        self.painter.queue_textures(out.textures_delta);
        self.next = out.viewport_output.get(&ViewportId::ROOT).and_then(|v| Instant::now().checked_add(v.repaint_delay));
        let size = self.window.inner_size();
        if size.width > 0 && size.height > 0 {
            self.painter.resize([size.width, size.height]).map_err(|e| e.0)?;
            let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
            let clear = self.ctx.global_style().visuals.window_fill.to_normalized_gamma_f32();
            let shot = app.take_settings_shot();
            let image = if immediate {
                self.painter.paint_immediate(clear, out.pixels_per_point, &prims, shot.is_some())
            } else {
                self.painter.paint(clear, out.pixels_per_point, &prims, shot.is_some())
            }
            .map_err(|e| e.0)?;
            if let (Some(path), Some(img)) = (shot, image) {
                crate::devtools::save_shot(&path, &img);
            }
            if !self.shown {
                // 画好第一帧才显示：用户刚在图片窗口里按的，系统让它到最前面
                self.shown = true;
                self.window.set_visible(true);
                crate::platform::windows::bring_to_front(self.hwnd);
                log::debug!("设置窗口：{:?}，排版 {:?} 点", crate::platform::windows::window_rect(self.hwnd), self.ctx.content_rect().size());
            }
        }
        self.dirty = false;
        Ok(close)
    }
}

/// 「LiteView 设置」（不以 LiteView 结尾：检查脚本按这个找图片窗口）
fn settings_title() -> String {
    let t = crate::i18n::tr();
    format!("{} {}", t.app_name, t.settings)
}

/// 窗口放在哪
#[derive(Clone, Copy)]
pub struct Place {
    /// 没有记下的位置：放在主屏中间
    pub centered: bool,
    /// 和别的 LiteView 窗口错开（多窗口）
    pub cascade: bool,
}

struct Host<'a, F: FnOnce(&egui::Context) -> App> {
    builder: ViewportBuilder,
    place: Place,
    renderers: Vec<&'static str>,
    guard: &'a mut crate::startup::Guard,
    create: Option<F>,
    proxy: EventLoopProxy<UserEvent>,
    running: Option<Running>,
    next_repaint: Option<Instant>,
    close: bool,
    outcome: Option<Outcome>,
}

/// 建窗口、按顺序试 renderers（"d3d11" / "warp"），然后跑到窗口关闭
pub fn run(builder: ViewportBuilder, place: Place, renderers: Vec<&'static str>, guard: &mut crate::startup::Guard, create: impl FnOnce(&egui::Context) -> App) -> Outcome {
    let event_loop = match EventLoop::<UserEvent>::with_user_event().build() {
        Ok(l) => l,
        Err(e) => return Outcome::NoRenderer(format!("event loop: {e}")),
    };
    let proxy = event_loop.create_proxy();
    let mut host = Host { builder, place, renderers, guard, create: Some(create), proxy, running: None, next_repaint: None, close: false, outcome: None };
    if let Err(e) = event_loop.run_app(&mut host) {
        return host.outcome.unwrap_or(Outcome::Failed(format!("event loop: {e}")));
    }
    host.outcome.unwrap_or(Outcome::Closed)
}

fn hwnd(window: &Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(windows::Win32::Foundation::HWND(w.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// 与 `egui_winit::create_window` 相同；no_gdi_layer = 窗口不要 GDI 那层（WS_EX_NOREDIRECTIONBITMAP，能透明的窗口用）
fn create_window(ctx: &egui::Context, event_loop: &ActiveEventLoop, builder: &ViewportBuilder, no_gdi_layer: bool) -> Result<Window, winit::error::OsError> {
    use winit::platform::windows::WindowAttributesExtWindows;
    let attrs = egui_winit::create_winit_window_attributes(ctx, builder.clone()).with_no_redirection_bitmap(no_gdi_layer);
    let window = event_loop.create_window(egui_winit::apply_monitor_to_window_attributes(attrs, builder, event_loop))?;
    egui_winit::apply_viewport_builder_to_window(ctx, &window, builder);
    Ok(window)
}

/// 能透明的窗口：无边框时的阴影按 egui-winit 处理 Decorations 的规则（无边框、不全屏时有），透出桌面时不要
/// （图片不是方的，方阴影不对）。没变时 winit 什么都不做
fn sync_shadow(r: &Running) {
    if r.painter.composited() {
        use winit::platform::windows::WindowExtWindows;
        r.window.set_undecorated_shadow(!r.window.is_decorated() && r.window.fullscreen().is_none() && !r.app.see_through);
    }
}

/// 所有显示器里最大的（逻辑点）：初始窗口不超过它（与 eframe 相同）
fn largest_monitor_points(event_loop: &ActiveEventLoop) -> egui::Vec2 {
    let max = event_loop.available_monitors().fold(egui::Vec2::ZERO, |m, mon| {
        let s = mon.size().to_logical::<f32>(mon.scale_factor());
        m.max(egui::vec2(s.width, s.height))
    });
    if max == egui::Vec2::ZERO { egui::Vec2::splat(16000.0) } else { max }
}

impl<F: FnOnce(&egui::Context) -> App> Host<'_, F> {
    /// 建窗口（先不显示）和画法、egui 状态，再建界面。返回失败原因时界面没有建
    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        ctx.options_mut(|o| o.max_passes = 2.try_into().expect("nonzero"));
        let mut builder = self.builder.clone().with_visible(false);
        if let Some(size) = builder.inner_size {
            builder = builder.with_inner_size(size.min(largest_monitor_points(event_loop)));
        }
        if self.place.centered
            && let Some(mon) = event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next())
        {
            let m = mon.size().to_logical::<f32>(mon.scale_factor());
            let inner = builder.inner_size.unwrap_or(egui::vec2(800.0, 600.0));
            if m.width > 0.0 && m.height > 0.0 {
                builder = builder.with_position([(m.width - inner.x) / 2.0, (m.height - inner.y) / 2.0]);
            }
        }
        // 无边框启动：画法挂到系统合成（Windows.UI.Composition）上，看有透明像素的图时能透出桌面。窗口建成没有 GDI 那层的
        // （有的话显示过一次系统标题栏，也就是进过编辑，那层就不透明了），只能在建窗口时决定；普通窗口照旧
        let borderless = builder.decorations == Some(false);
        let composited = borderless && crate::platform::d3d11::composition_available();
        // 先校正普通窗口的位置再最大化，否则最大化时在屏内，点击还原却会回到失效的屏外坐标。
        let maximized = builder.maximized == Some(true);
        builder = builder.with_maximized(false);
        let window = Arc::new(create_window(&ctx, event_loop, &builder, composited).map_err(|e| format!("create window: {e}"))?);
        let hwnd = hwnd(&window).ok_or("no HWND")?;
        // 窗口还没显示，看不到挪动
        crate::platform::windows::use_system_dpi_rect(hwnd.0 as isize);
        crate::platform::windows::recover_offscreen_window(hwnd.0 as isize);
        if self.place.cascade {
            crate::platform::windows::cascade(hwnd.0 as isize, crate::i18n::tr().app_name, (CASCADE_STEP * window.scale_factor()).round() as i32);
        }
        if maximized {
            window.set_maximized(true);
        }
        crate::platform::windows::keep_resize_aspect(hwnd.0 as isize);
        let mut last = String::new();
        let mut painter = None;
        for name in self.renderers.clone() {
            // 先记下再建设备：驱动在建设备 / 交换链时崩溃，下次启动也能跳过它
            self.guard.begin(name);
            let driver = if name == "warp" { Driver::Warp } else { Driver::Hardware };
            let size = window.inner_size();
            let make: fn(_, _, _) -> _ = if composited { Painter::new_composited } else { Painter::new };
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(hwnd, driver, [size.width, size.height])));
            let err = match made {
                Ok(Ok(p)) => {
                    log::info!("显卡接口：{}（{}）", crate::gpu::display_name(name), p.adapter);
                    painter = Some(p);
                    break;
                }
                Ok(Err(e)) => e.to_string(),
                Err(payload) => crate::startup::last_panic(payload.as_ref()),
            };
            log::warn!("用 {name} 启动失败：{err}");
            crate::startup::append_error_log(&format!("{name}: {err}"));
            self.guard.fail(name, &err);
            last = err;
        }
        let Some(painter) = painter else { return Err(last) };
        let mut info = ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &ctx, &window, true);
        let ppp = egui_winit::pixels_per_point(&ctx, &window);
        ctx.input_mut(|i| {
            i.raw.viewports.insert(ViewportId::ROOT, info.clone());
            i.pixels_per_point = ppp;
        });
        let proxy = Mutex::new(self.proxy.clone());
        ctx.set_request_repaint_callback(move |r| {
            let e = UserEvent::RequestRepaint { when: Instant::now() + r.delay, pass: r.current_cumulative_pass_nr };
            if let Ok(p) = proxy.lock() {
                let _ = p.send_event(e);
            }
        });
        let mut state = egui_winit::State::new(ctx.clone(), ViewportId::ROOT, event_loop, Some(window.scale_factor() as f32), event_loop.system_theme(), Some(painter.max_texture_side));
        state.init_accesskit(event_loop, &window, self.proxy.clone());
        let create = self.create.take().ok_or("app already created")?;
        let mut app = create(&ctx);
        use super::frameless::SeeThrough;
        app.see_through_avail = match (borderless, painter.composited()) {
            (true, true) => SeeThrough::Yes,
            (true, false) => SeeThrough::No,
            (false, _) => SeeThrough::Restart,
        };
        if borderless && !painter.composited() {
            log::warn!("无边框窗口透不出桌面（系统合成用不了）");
        }
        self.running = Some(Running {
            window,
            painter,
            state,
            ctx,
            app,
            info,
            actions: Vec::new(),
            screenshot: None,
            shown: false,
            beginning: Instant::now(),
            dock: None,
            dock_failed: false,
            settings_win: None,
            held: Held::None,
            moved: false,
            resized_painted: false,
        });
        self.next_repaint = Some(Instant::now());
        Ok(())
    }

    /// 跑一帧界面并画出来（与 eframe 的 run_ui_and_paint 同样的顺序）。返回 Err 时要退出。
    /// immediate = WM_SIZE 同步改大小：跳过省电休眠和垂直同步阻塞，并清掉 CS_HREDRAW 留下的无效区
    fn paint(&mut self, immediate: bool) -> Result<(), String> {
        let Some(r) = &mut self.running else { return Ok(()) };
        r.moved = false;
        egui_winit::update_viewport_info(&mut r.info, &r.ctx, &r.window, false);
        let mut raw = r.state.take_egui_input(&r.window);
        raw.time = Some(r.beginning.elapsed().as_secs_f64());
        raw.viewports.insert(ViewportId::ROOT, r.info.clone());
        if let Some(shot) = r.screenshot.take() {
            raw.events.push(shot);
        }
        r.app.inject_input(&r.ctx, &mut raw);
        let close_requested = raw.viewport().close_requested();
        let hwnd = hwnd(&r.window).map(|h| h.0 as isize);
        let app = &mut r.app;
        let started = Instant::now();
        let out = r.ctx.run_ui(raw, |ui| app.frame(ui, hwnd, !immediate));
        r.info.events.clear();
        // 下一帧按这一帧要的时间排（帧里所有重绘请求取最早的）；之前排下的时间已经由这一帧画过了
        let delay = out.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        self.next_repaint = started.checked_add(delay).map(|t| if r.window.is_minimized() == Some(true) { t.max(started + HIDDEN_REPAINT) } else { t });
        if close_requested && !out.viewport_output.get(&ViewportId::ROOT).is_some_and(|v| v.commands.contains(&egui::ViewportCommand::CancelClose)) {
            self.close = true;
        }
        r.state.handle_platform_output(&r.window, out.platform_output);
        r.painter.queue_textures(out.textures_delta);
        let size = r.window.inner_size();
        // 最小化时窗口是 0×0：只让逻辑往前走，不画（纹理变化攒着，下次一起交）
        if size.width > 0 && size.height > 0 {
            r.painter.resize([size.width, size.height]).map_err(|e| e.0)?;
            let prims = r.ctx.tessellate(out.shapes, out.pixels_per_point);
            let mut shots = Vec::new();
            r.actions.retain(|a| match a {
                ActionRequested::Screenshot(u) => {
                    shots.push(u.clone());
                    false
                }
                _ => true,
            });
            // 透出桌面时清成全透明（画布没画背景）；DWM 的圆角、细边框跟着换
            let see_through = r.app.see_through && r.painter.composited();
            sync_shadow(r);
            let clear = if see_through { [0.0; 4] } else { r.app.background() };
            let image = if immediate {
                r.painter.paint_immediate(clear, out.pixels_per_point, &prims, !shots.is_empty())
            } else {
                r.painter.paint(clear, out.pixels_per_point, &prims, !shots.is_empty())
            }
            .map_err(|e| e.0)?;
            r.resized_painted = immediate;
            // 窗口变好大小后按新大小画出了一帧：回到拉伸铺满（缓冲区和窗口一样大时两种一样）
            if r.held == Held::Applied {
                r.painter.hold_content(None);
                r.held = Held::None;
            }
            if let (Some(image), Some(user_data)) = (image, shots.pop()) {
                r.screenshot = Some(egui::Event::Screenshot { viewport_id: ViewportId::ROOT, user_data, image: Arc::new(image) });
                r.ctx.request_repaint();
            }
            if let Some(d) = &mut r.dock {
                d.dirty = true;
            }
            if !r.shown {
                // 画好第一帧才显示（之前显示会白屏闪一下；驱动卡住时也不会出现一个空窗口）
                r.shown = true;
                r.window.set_visible(true);
            }
        }
        for a in r.actions.drain(..) {
            match a {
                ActionRequested::Cut => r.state.egui_input_mut().events.push(egui::Event::Cut),
                ActionRequested::Copy => r.state.egui_input_mut().events.push(egui::Event::Copy),
                ActionRequested::Paste => {
                    if let Some(text) = r.state.clipboard_text().map(|t| t.replace("\r\n", "\n")).filter(|t| !t.is_empty()) {
                        r.state.egui_input_mut().events.push(egui::Event::Paste(text));
                    }
                }
                ActionRequested::Screenshot(_) => {}
            }
        }
        if let Some(v) = out.viewport_output.get(&ViewportId::ROOT) {
            egui_winit::process_viewport_commands(&r.ctx, &mut r.info, v.commands.clone(), &r.window, &mut r.actions);
        }
        // 这一帧刚换的标题栏也算上（egui-winit 处理 Decorations 时会重设阴影）
        sync_shadow(r);
        // 无边框时窗口包着图片：画完这一帧再一次改好位置和大小（Resized 会马上按新大小再画）。
        // 为菜单、对话框临时变大 / 变回去：先让上一帧不拉伸、留在原来的地方，等画刷的改动生效（about_to_wait）再改窗口，
        // 不然新大小的帧画出来之前，DWM 会把上一帧拉伸铺满整个窗口闪一下
        if let (Some((rect, ratio)), Some(h)) = (r.app.take_window_rect(), hwnd) {
            match ratio {
                Some(ratio) if r.painter.composited() => {
                    r.painter.hold_content(Some(ratio));
                    r.held = Held::Pending(rect);
                }
                _ => crate::platform::windows::set_window_rect(h, rect),
            }
        }
        Ok(())
    }

    /// 浮动工具栏的小窗口：界面要时建，短暂隐藏时复用、画、放到图片窗口下面；鼠标在不在它上面告诉界面
    fn dock_tick(&mut self, event_loop: &ActiveEventLoop) {
        let Some(r) = &mut self.running else { return };
        if !r.app.dock_allowed() {
            if r.dock.take().is_some() {
                r.app.set_dock_hover(false);
            }
            r.dock_failed = false;
            return;
        }
        let wanted = r.shown && r.app.dock_wanted() && r.window.is_minimized() != Some(true);
        if !wanted {
            if let Some(d) = &mut r.dock {
                // 藏起来后它不再画，输入框的焦点也不会再变：按键还给图片窗口
                d.typing = false;
                d.stray_since = None;
                if d.rect.take().is_some() {
                    let front = crate::platform::windows::is_foreground(d.hwnd);
                    crate::platform::windows::hide(d.hwnd);
                    if front && let Some(main) = hwnd(&r.window) {
                        crate::platform::windows::bring_to_front(main.0 as isize);
                    }
                }
                let now = Instant::now();
                let deadline = *d.release_at.get_or_insert_with(|| now + Duration::from_secs(15));
                if now >= deadline {
                    r.dock = None;
                } else {
                    self.next_repaint = Some(self.next_repaint.map_or(deadline, |t| t.min(deadline)));
                }
            }
            r.app.set_dock_hover(false);
            return;
        }
        if r.dock.is_none() && !r.dock_failed {
            match Dock::new(event_loop, &r.window, &r.painter, &r.ctx) {
                Ok(d) => r.dock = Some(d),
                Err(e) => {
                    log::warn!("浮动工具栏的小窗口建不起来：{e}");
                    r.dock_failed = true;
                }
            }
        }
        let Some(d) = &mut r.dock else { return };
        d.release_at = None;
        use crate::platform::windows as win;
        let main = hwnd(&r.window).map(|h| h.0 as isize);
        // 信息面板让主窗口临时变大时，仍按原来的图片窗口放工具栏，按钮在屏幕上不动。
        let around = main.and_then(|m| Some((r.app.grown.map(|g| g.home).or_else(|| win::window_rect(m))?, win::work_area(m)?)));
        // 画；透明时画完看弹出菜单该往哪边开，变了（图片窗口挪到了屏幕底边附近 / 挪开了）就按新的再画一次才显示
        for _ in 0..2 {
            if d.dirty || r.app.dock_shot().is_some() || d.next.is_some_and(|t| Instant::now() >= t) {
                match d.paint(&mut r.app) {
                    Ok(true) => {
                        r.resized_painted = false;
                        r.window.request_redraw();
                    }
                    Ok(false) => {}
                    Err(e) => log::warn!("浮动工具栏画不出来：{e}"),
                }
            }
            let (Some((mr, work)), true) = (around, d.float && d.bar.2 > d.bar.0) else { break };
            let bar = (d.bar.2 - d.bar.0, d.bar.3 - d.bar.1);
            // 往下开时工具栏下面留着的地方：排版区的高减掉上面留的边和工具栏
            let room = d.size.1 - bar.1 - if d.up { d.size.1 - d.bar.3 } else { d.bar.1 };
            let up = super::frameless::dock_opens_up(super::frameless::dock_rect(mr, bar, work, DOCK_GAP), room, work);
            if up == d.up {
                break;
            }
            d.up = up;
            d.dirty = true;
        }
        if let Some(t) = d.next {
            self.next_repaint = Some(self.next_repaint.map_or(t, |n| n.min(t)));
        }
        // 点输入框时它被放到了最前面（WS_EX_NOACTIVATE 也挡不住）。打完（回车、选了预设、点了外面）还在最前面：
        // 等一小会儿（点的那一下先画完）再把最前面还给图片窗口，不然快捷键都到了它这里
        if !d.typing && win::is_foreground(d.hwnd) {
            let since = *d.stray_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= DOCK_REFOCUS {
                d.stray_since = None;
                if let Some(m) = main {
                    win::bring_to_front(m);
                }
            } else {
                let t = since + DOCK_REFOCUS;
                self.next_repaint = Some(self.next_repaint.map_or(t, |n| n.min(t)));
            }
        } else {
            d.stray_since = None;
        }
        if let (Some((mr, work)), true) = (around, d.bar.2 > d.bar.0 && d.size.0 > 0) {
            // 按工具栏放。不透明时提示、弹出菜单只让窗口往右、往下变大；透明时窗口大小不变，工具栏在里面留了边的地方
            let at = super::frameless::dock_rect(mr, (d.bar.2 - d.bar.0, d.bar.3 - d.bar.1), work, DOCK_GAP);
            let (l, t) = (at.0 - d.bar.0, at.1 - d.bar.1);
            let rect = (l, t, l + d.size.0.max(d.bar.2), t + d.size.1.max(d.bar.3));
            if d.float && d.region != d.parts {
                win::set_window_region(d.hwnd, &d.parts);
                d.region.clone_from(&d.parts);
            }
            if d.rect != Some(rect) {
                win::show_at(d.hwnd, rect);
                d.rect = Some(rect);
            }
            let on = win::cursor_pos().is_some_and(|(x, y)| {
                let inside = |q: &(i32, i32, i32, i32)| x >= q.0 && x < q.2 && y >= q.1 && y < q.3;
                // 透明时只有画出来的几块算
                if d.float { d.parts.iter().any(|q| inside(&(q.0 + l, q.1 + t, q.2 + l, q.3 + t))) } else { inside(&rect) }
            });
            r.app.set_dock_hover(on);
        }
    }

    /// 单独的设置窗口：开着设置时建（建不起来就让界面画在图片窗口里）、画；关掉设置时放掉
    fn settings_tick(&mut self, event_loop: &ActiveEventLoop) {
        let Some(r) = &mut self.running else { return };
        let wanted = r.app.settings_page.is_some() && !r.app.settings_window_failed;
        if !wanted {
            if r.settings_win.take().is_some() {
                // 关掉后回到图片窗口
                if let Some(main) = hwnd(&r.window) {
                    crate::platform::windows::bring_to_front(main.0 as isize);
                }
            }
            return;
        }
        if r.settings_win.is_none() {
            match SettingsWin::new(event_loop, &r.window, &r.painter, &self.proxy) {
                Ok(w) => r.settings_win = Some(w),
                Err(e) => {
                    log::warn!("设置窗口建不起来，画在图片窗口里：{e}");
                    r.app.settings_window_failed = true;
                    request_main_redraw(r);
                    return;
                }
            }
        }
        let Some(w) = &mut r.settings_win else { return };
        if std::mem::take(&mut r.app.settings_focus) && w.shown {
            crate::platform::windows::bring_to_front(w.hwnd);
        }
        // 开发脚本要设置窗口的截图：画一帧时截
        if r.app.settings_shot_pending() {
            w.dirty = true;
        }
        if w.dirty || w.next.is_some_and(|t| Instant::now() >= t) {
            match w.paint(&mut r.app, false) {
                Ok(true) => {
                    r.app.close_settings();
                    r.resized_painted = false;
                    r.window.request_redraw();
                }
                Ok(false) => {}
                Err(e) => log::warn!("设置窗口画不出来：{e}"),
            }
        }
        if let Some(t) = r.settings_win.as_ref().and_then(|w| w.next) {
            self.next_repaint = Some(self.next_repaint.map_or(t, |n| n.min(t)));
        }
    }

    fn sync_moved(&mut self) {
        let Some(r) = &mut self.running else { return };
        if std::mem::take(&mut r.moved) {
            egui_winit::update_viewport_info(&mut r.info, &r.ctx, &r.window, false);
            r.app.record_viewport(&r.info);
        }
    }

    fn paint_or_exit(&mut self, event_loop: &ActiveEventLoop, immediate: bool) {
        if let Err(e) = self.paint(immediate) {
            log::error!("画图失败：{e}");
            self.outcome = Some(Outcome::Failed(e));
            event_loop.exit();
        } else if self.close {
            event_loop.exit();
        }
    }
}

/// 标记需要重绘主窗口（清掉刚做完 Resized 同步绘制的跳过标记）
fn request_main_redraw(r: &mut Running) {
    r.resized_painted = false;
    r.window.request_redraw();
}

/// 窗口纯移动（大小与缩放都没变）时由 DWM 直接合成，不需要触发 WM_PAINT 重绘；
/// 否则拖动窗口期间每次 WM_WINDOWPOSCHANGED 都会引发重绘并阻塞系统的拖窗循环。
/// 无边框小窗口为菜单 / 对话框临时变大着时除外（`sync_grown_box` 要检测窗口被系统挪走）。
fn needs_repaint_on_event(event: &WindowEvent, egui_repaint: bool, grown: bool) -> bool {
    if matches!(event, WindowEvent::Moved(_)) && !grown {
        return false;
    }
    egui_repaint
}

impl<F: FnOnce(&egui::Context) -> App> ApplicationHandler<UserEvent> for Host<'_, F> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() || self.outcome.is_some() {
            return;
        }
        if let Err(e) = self.start(event_loop) {
            self.outcome = Some(Outcome::NoRenderer(e));
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // 设置窗口：交给它自己的 egui；关闭按钮 = 关掉设置；改大小时同步重画（拖动改大小时系统的循环里不走 about_to_wait）
        if let Some(r) = self.running.as_mut()
            && let Some(w) = r.settings_win.as_mut().filter(|w| w.window.id() == id)
        {
            match event {
                WindowEvent::CloseRequested => {
                    r.app.close_settings();
                    r.resized_painted = false;
                    r.window.request_redraw();
                }
                WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => {
                    let _ = w.state.on_window_event(&w.window, &event);
                    if let Err(e) = w.paint(&mut r.app, true) {
                        log::warn!("设置窗口画不出来：{e}");
                    }
                }
                _ => {
                    let repaint = needs_repaint_on_event(&event, w.state.on_window_event(&w.window, &event).repaint, false);
                    if repaint || matches!(event, WindowEvent::RedrawRequested) {
                        w.dirty = true;
                    }
                }
            }
            return;
        }
        // 浮动工具栏的小窗口：交给它自己的 egui，画留到 about_to_wait
        if let Some(d) = self.running.as_mut().and_then(|r| r.dock.as_mut()).filter(|d| d.window.id() == id) {
            if !matches!(event, WindowEvent::CloseRequested) && (d.state.on_window_event(&d.window, &event).repaint || matches!(event, WindowEvent::RedrawRequested)) {
                d.dirty = true;
            }
            return;
        }
        let Some(r) = &mut self.running else { return };
        // 小窗口的输入框有焦点：按键、输入法转给它，图片窗口不处理（否则打的字会变成快捷键：Delete 删文件、方向键翻页）。
        // 修饰键两边都要知道
        // 在图片窗口上按了鼠标：小窗口里开着的弹出菜单关掉（它自己收不到这一下，以前要回去点工具栏才关）
        if let (WindowEvent::MouseInput { state: winit::event::ElementState::Pressed, .. }, Some(d)) = (&event, r.dock.as_mut())
            && egui::Popup::is_any_open(&d.ctx)
        {
            egui::Popup::close_all(&d.ctx);
            d.dirty = true;
        }
        if let Some(d) = r.dock.as_mut().filter(|d| d.typing) {
            let modifiers = matches!(event, WindowEvent::ModifiersChanged(_));
            if modifiers || matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_)) {
                let _ = d.state.on_window_event(&d.window, &event);
                d.dirty = true;
                if !modifiers {
                    return;
                }
            }
        }
        let mut paint_now = false;
        match &event {
            WindowEvent::RedrawRequested => {
                let due = self.next_repaint.is_some_and(|t| Instant::now() >= t);
                if std::mem::take(&mut r.resized_painted) && !due && r.state.egui_input().events.is_empty() {
                    return;
                }
                self.paint_or_exit(event_loop, false);
                return;
            }
            // 用户拖动改变大小时要在这里同步画，否则系统合成器会拉伸旧画面、闪烁（eframe 同样）
            WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => {
                if let Err(e) = r.painter.resize([s.width, s.height]) {
                    self.outcome = Some(Outcome::Failed(e.0));
                    event_loop.exit();
                    return;
                }
                paint_now = true;
            }
            WindowEvent::Moved(_) => {
                let first = !std::mem::replace(&mut r.moved, true);
                if first && r.dock.as_ref().is_some_and(|d| d.rect.is_some()) {
                    let _ = self.proxy.send_event(UserEvent::Wake);
                }
            }
            WindowEvent::CloseRequested => {
                if self.close {
                    event_loop.exit();
                    return;
                }
                r.resized_painted = false;
                r.info.events.push(egui::ViewportEvent::Close);
                r.ctx.request_repaint();
            }
            _ => {}
        }
        let grown = r.app.grown.is_some();
        let Running { window, state, resized_painted, .. } = r;
        let response = state.on_window_event(window, &event);
        if self.close {
            event_loop.exit();
        } else if paint_now {
            self.paint_or_exit(event_loop, true);
        } else if needs_repaint_on_event(&event, response.repaint, grown) {
            *resized_painted = false;
            window.request_redraw();
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        let Some(r) = &mut self.running else { return };
        match event {
            UserEvent::RequestRepaint { when, pass } => {
                let now = r.ctx.cumulative_pass_nr_for(ViewportId::ROOT);
                // 只管帧外的请求（后台线程等）。帧里的请求已经算进那一帧的 repaint_delay（见 paint）；它们的回调
                // 要等 Present 等完垂直同步才送到，这时再按它排就会多画一帧（30 ms 一帧的动图每帧画两次）
                if now == pass {
                    let minimized = r.window.is_minimized() == Some(true);
                    let when = if minimized { when.max(Instant::now() + HIDDEN_REPAINT) } else { when };
                    self.next_repaint = Some(self.next_repaint.map_or(when, |t| t.min(when)));
                }
            }
            // 读屏软件读设置窗口
            UserEvent::AccessKit(e) if r.settings_win.as_ref().is_some_and(|w| w.window.id() == e.window_id) => {
                let Some(w) = &mut r.settings_win else { return };
                match e.window_event {
                    accesskit_winit::WindowEvent::InitialTreeRequested => w.ctx.enable_accesskit(),
                    accesskit_winit::WindowEvent::ActionRequested(req) => w.state.on_accesskit_action_request(req),
                    accesskit_winit::WindowEvent::AccessibilityDeactivated => w.ctx.disable_accesskit(),
                }
                w.dirty = true;
            }
            UserEvent::AccessKit(e) => match e.window_event {
                accesskit_winit::WindowEvent::InitialTreeRequested => {
                    r.ctx.enable_accesskit();
                    self.next_repaint = Some(Instant::now());
                }
                accesskit_winit::WindowEvent::ActionRequested(req) => {
                    r.state.on_accesskit_action_request(req);
                    request_main_redraw(r);
                }
                accesskit_winit::WindowEvent::AccessibilityDeactivated => r.ctx.disable_accesskit(),
            },
            UserEvent::Wake => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.sync_moved();
        if let Some(r) = &mut self.running {
            r.resized_painted = false;
        }
        // 画刷的改动随这一轮消息提交了：现在改窗口大小（之后的 Resized 按新大小画）
        if let Some(r) = &mut self.running
            && let Held::Pending(rect) = r.held
        {
            r.held = Held::Applied;
            if let Some(h) = hwnd(&r.window) {
                crate::platform::windows::set_window_rect(h.0 as isize, rect);
            }
        }
        self.dock_tick(event_loop);
        self.settings_tick(event_loop);
        if let Some(t) = self.next_repaint
            && Instant::now() >= t
        {
            self.next_repaint = None;
            if let Some(r) = &mut self.running {
                // 最小化 / 还没显示的窗口收不到 RedrawRequested：直接跑这一帧
                if r.window.is_minimized() == Some(true) || !r.shown {
                    self.paint_or_exit(event_loop, false);
                } else {
                    request_main_redraw(r);
                }
            }
        }
        event_loop.set_control_flow(match self.next_repaint {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.sync_moved();
        if let Some(r) = &mut self.running {
            r.app.exit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_a_window_does_not_force_redraw_unless_temporarily_grown() {
        let moved = WindowEvent::Moved(winit::dpi::PhysicalPosition::new(320, 180));
        assert!(!needs_repaint_on_event(&moved, true, false));
        assert!(!needs_repaint_on_event(&moved, false, false));
        assert!(needs_repaint_on_event(&moved, true, true));
        assert!(!needs_repaint_on_event(&moved, false, true));

        let focused = WindowEvent::Focused(true);
        assert!(needs_repaint_on_event(&focused, true, false));
        assert!(!needs_repaint_on_event(&focused, false, false));
    }
}
