//! 开发用：按脚本回放操作并截图，用来检查界面（环境变量 `LITEVIEW_SCRIPT`，内容或文件路径）。
//! 每行一条：`wait 300`、`waitimage`、`waitloaded`（当前图片显示或报错）、`key ctrl+r`、`keydown right` / `keyup right`（按住期间
//! 像系统一样 500 ms 后每 33 ms 重复一次）、`move 100 200`、`click 100 200`、`rclick x y`、`dclick x y`、`down x y`、`up`、
//! `drag x1 y1 x2 y2 步数`、`wheel -3`、`text 要输入的文字`、`shot out.png`、`shotsettings out.png`（单独的设置窗口，Windows）、
//! `shotdock out.png`（浮动工具栏的小窗口，Windows；透明的地方透明，日志里记下它在哪、算它的是哪几块）、
//! `trace 标记`（日志里记下时间、内存、帧数和当前图的文件名）、`quit`。坐标是逻辑像素。

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};

/// Opt-in benchmark data; no sampling, timer or output without LITEVIEW_PROFILE.
/// Measures app UI updates, excluding the frame limiter and GPU presentation.
pub(crate) struct FrameProfile {
    path: std::path::PathBuf,
    samples: Vec<(f64, f64)>,
}

impl FrameProfile {
    pub(crate) fn from_env() -> Option<Self> {
        std::env::var_os("LITEVIEW_PROFILE").map(|path| Self { path: path.into(), samples: Vec::new() })
    }

    pub(crate) fn record(&mut self, start: Instant) {
        if self.samples.len() < 50_000 {
            let elapsed_us = start.elapsed().as_secs_f64() * 1_000_000.0;
            self.samples.push((crate::platform::ms_since_process_start(), elapsed_us));
        }
    }

    pub(crate) fn write(&self, thumbnails: &crate::viewer::thumbnails::Stats) {
        let report = serde_json::json!({"samples_ms_us": self.samples, "thumbnails": thumbnails});
        if let Ok(file) = std::fs::File::create(&self.path) {
            let _ = serde_json::to_writer(file, &report);
        }
    }
}

/// Opt-in local report for packaged activation tests; no settings or associations are changed.
pub fn write_diagnostics(path: &std::path::Path) -> std::io::Result<()> {
    let identity = crate::platform::package::identity();
    #[cfg(windows)]
    let package_local_folder = crate::platform::package::local_data_dir();
    #[cfg(not(windows))]
    let package_local_folder: Option<std::path::PathBuf> = None;
    let report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "packaged": identity.is_some(),
        "package_family": identity.map(|id| &id.family),
        "application_id": identity.and_then(|id| id.application_id.as_ref()),
        "config_dir": crate::settings::config_dir(),
        "package_local_folder": package_local_folder,
    });
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    serde_json::to_writer_pretty(file, &report).map_err(std::io::Error::other)
}

#[derive(Debug)]
enum Step {
    Wait(Duration),
    WaitImage,
    WaitLoaded,
    Key(Modifiers, Key),
    /// 按下 / 松开（按住期间自动重复）
    KeyDown(Modifiers, Key),
    KeyUp(Modifiers, Key),
    Move(Pos2),
    Button(PointerButton, bool),
    Wheel(f32),
    /// 输入文字（与输入法上屏一样）
    Text(String),
    Shot(String),
    /// 单独的设置窗口截图（窗口循环去截）
    ShotSettings(String),
    ShotDock(String),
    Trace(String),
    Quit,
}

#[derive(Clone, Copy, Default)]
pub(crate) enum LoadState {
    #[default]
    Pending,
    Shown,
    Error,
}

#[derive(Default)]
pub struct Script {
    steps: VecDeque<Step>,
    until: Option<Instant>,
    pos: Pos2,
    shot: Option<String>,
    /// 要截的设置窗口截图（窗口循环取走）
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) settings_shot: Option<String>,
    /// 要截的浮动工具栏小窗口截图（窗口循环取走）
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) dock_shot: Option<String>,
    image_ready: bool,
    load_state: LoadState,
    first_frame: bool,
    /// keydown 按着的键和下一次重复的时刻
    held: Option<(Modifiers, Key, Instant)>,
}

impl Script {
    pub fn from_env() -> Self {
        let Some(v) = std::env::var_os("LITEVIEW_SCRIPT") else { return Self::default() };
        let text = std::fs::read_to_string(&v).unwrap_or_else(|_| v.to_string_lossy().into_owned());
        Self { steps: parse(&text), ..Self::default() }
    }

    /// current：当前显示的图（`trace` 记下它的文件名）
    pub fn inject(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput, current: Option<&std::path::Path>) {
        // 按住的键：与系统的按键重复一样（winit 送的是 pressed + repeat）
        if let Some((m, key, at)) = &mut self.held {
            let now = Instant::now();
            if now >= *at {
                raw.events.push(Event::Key { key: *key, physical_key: None, pressed: true, repeat: true, modifiers: *m });
                *at = (*at + Duration::from_millis(33)).max(now);
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if let Some(path) = &self.shot
            && let Some(img) = raw.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        {
            save_shot(path, &img);
            self.shot = None;
        }
        if self.shot.is_some() || self.until.is_some_and(|t| Instant::now() < t) {
            ctx.request_repaint_after(Duration::from_millis(16));
            return;
        }
        self.until = None;
        let Some(step) = self.steps.pop_front() else { return };
        match step {
            Step::Wait(d) => self.until = Some(Instant::now() + d),
            Step::WaitImage => {
                if !self.image_ready {
                    self.steps.push_front(Step::WaitImage);
                }
            }
            Step::WaitLoaded => match self.load_state {
                LoadState::Pending => self.steps.push_front(Step::WaitLoaded),
                LoadState::Shown => log::info!("image-state shown"),
                LoadState::Error => log::info!("image-state error"),
            },
            Step::Key(m, key) => {
                raw.events.push(Event::ModifiersChanged(m));
                // 与 egui-winit 一致：Ctrl+C → Copy，Ctrl+X / Shift+Del → Cut（不再有按下的按键事件）
                if m.command && key == Key::C {
                    raw.events.push(Event::Copy);
                } else if (m.command && key == Key::X) || (cfg!(windows) && m.shift && key == Key::Delete) {
                    raw.events.push(Event::Cut);
                } else {
                    raw.events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m });
                }
                raw.events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: m });
            }
            Step::KeyDown(m, key) => {
                raw.events.push(Event::ModifiersChanged(m));
                raw.events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m });
                self.held = Some((m, key, Instant::now() + Duration::from_millis(500)));
            }
            Step::KeyUp(m, key) => {
                raw.events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: m });
                raw.events.push(Event::ModifiersChanged(Modifiers::NONE));
                self.held = None;
            }
            Step::Move(p) => {
                self.pos = p;
                raw.events.push(Event::PointerMoved(p));
            }
            Step::Button(button, pressed) => {
                raw.events.push(Event::PointerButton { pos: self.pos, button, pressed, modifiers: Modifiers::NONE });
            }
            Step::Wheel(lines) => raw.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, lines),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }),
            Step::Text(s) => raw.events.push(Event::Text(s)),
            Step::Shot(path) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                self.shot = Some(path);
            }
            Step::ShotSettings(path) => self.settings_shot = Some(path),
            Step::ShotDock(path) => self.dock_shot = Some(path),
            Step::Trace(label) => log::info!(
                "trace {label}：{:.0} ms，内存 {:.0} MB，第 {} 帧，当前 {}",
                crate::platform::ms_since_process_start(),
                crate::platform::memory_mb(),
                ctx.cumulative_frame_nr(),
                current.map(crate::natsort::file_name).unwrap_or_default()
            ),
            Step::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
        ctx.request_repaint();
    }

    pub(crate) fn after_frame(&mut self, ctx: &egui::Context, image_ready: bool, load_state: LoadState) {
        if !self.first_frame {
            self.first_frame = true;
            log::info!("启动 {:.0} ms：第一帧", crate::platform::ms_since_process_start());
        }
        self.image_ready = image_ready;
        self.load_state = load_state;
        if !self.steps.is_empty() || self.shot.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}

fn parse(text: &str) -> VecDeque<Step> {
    let mut out = VecDeque::new();
    for line in text.lines().flat_map(|l| l.split(';')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| w.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
        let at = || pos2(num(1), num(2));
        match w.first().copied() {
            Some("wait") => out.push_back(Step::Wait(Duration::from_millis(num(1) as u64))),
            Some("waitimage") => out.push_back(Step::WaitImage),
            Some("waitloaded") => out.push_back(Step::WaitLoaded),
            Some(c @ ("key" | "keydown" | "keyup")) => {
                if let Some((m, k)) = w.get(1).and_then(|s| parse_key(s)) {
                    out.push_back(match c {
                        "keydown" => Step::KeyDown(m, k),
                        "keyup" => Step::KeyUp(m, k),
                        _ => Step::Key(m, k),
                    });
                }
            }
            Some("move") => out.push_back(Step::Move(at())),
            // 按下 / 松开左键（down 带坐标时先移过去）
            Some("down") => {
                if w.len() >= 3 {
                    out.push_back(Step::Move(at()));
                }
                out.push_back(Step::Button(PointerButton::Primary, true));
            }
            Some("up") => out.push_back(Step::Button(PointerButton::Primary, false)),
            // drag x1 y1 x2 y2 [步数]：按住左键从一点拖到另一点
            Some("drag") => {
                let (a, b) = (pos2(num(1), num(2)), pos2(num(3), num(4)));
                let n = (num(5) as usize).max(1);
                out.push_back(Step::Move(a));
                out.push_back(Step::Button(PointerButton::Primary, true));
                for i in 1..=n {
                    out.push_back(Step::Move(a + (b - a) * (i as f32 / n as f32)));
                }
                out.push_back(Step::Button(PointerButton::Primary, false));
            }
            Some(c @ ("click" | "rclick" | "dclick")) => {
                let b = if c == "rclick" { PointerButton::Secondary } else { PointerButton::Primary };
                out.push_back(Step::Move(at()));
                for _ in 0..if c == "dclick" { 2 } else { 1 } {
                    out.push_back(Step::Button(b, true));
                    out.push_back(Step::Button(b, false));
                }
            }
            Some("wheel") => out.push_back(Step::Wheel(num(1))),
            // text 后面整行都是要输入的文字
            Some("text") => out.push_back(Step::Text(line.trim_start().strip_prefix("text").unwrap_or("").trim_start().to_string())),
            Some("shot") => out.push_back(Step::Shot(w.get(1).unwrap_or(&"shot.png").to_string())),
            Some("shotsettings") => out.push_back(Step::ShotSettings(w.get(1).unwrap_or(&"settings.png").to_string())),
            Some("shotdock") => out.push_back(Step::ShotDock(w.get(1).unwrap_or(&"dock.png").to_string())),
            Some("trace") => out.push_back(Step::Trace(w.get(1).unwrap_or(&"").to_string())),
            Some("quit") => out.push_back(Step::Quit),
            _ => {}
        }
    }
    out
}

fn parse_key(s: &str) -> Option<(Modifiers, Key)> {
    let mut m = Modifiers::NONE;
    let mut key = None;
    for part in s.split('+') {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" => m.command = true,
            "shift" => m.shift = true,
            "alt" => m.alt = true,
            other => {
                key = Key::from_name(part).or_else(|| {
                    Key::ALL.iter().copied().find(|k| k.name().eq_ignore_ascii_case(other) || format!("{k:?}").eq_ignore_ascii_case(other) || k.symbol_or_name() == other)
                })
            }
        }
    }
    if m.command {
        m.ctrl = !cfg!(target_os = "macos");
        m.mac_cmd = cfg!(target_os = "macos");
    }
    key.map(|k| (m, k))
}

/// 截图存成 PNG（透明的地方透明）
pub(crate) fn save_shot(path: &str, img: &egui::ColorImage) {
    let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    let r = image::save_buffer(path, &rgba, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8);
    log::info!("截图 {path}：{r:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_script() {
        let s = parse("wait 10; key ctrl+r\nclick 5 6\nshot a.png; quit");
        assert_eq!(s.len(), 7);
        assert!(matches!(s[1], Step::Key(m, Key::R) if m.command));
        assert!(matches!(parse_key("Escape"), Some((_, Key::Escape))));
        assert!(matches!(parse_key("escape"), Some((_, Key::Escape))));
        assert!(matches!(parse_key("enter"), Some((_, Key::Enter))));
        assert!(matches!(parse_key("ArrowRight"), Some((_, Key::ArrowRight))));
        assert!(matches!(parse_key("ctrl+shift+x"), Some((m, Key::X)) if m.command && m.shift));
        assert!(matches!(parse_key("["), Some((_, Key::OpenBracket))));
        assert!(matches!(parse("waitloaded")[0], Step::WaitLoaded));
        let held = parse("keydown right; wait 900; keyup right");
        assert!(matches!(held[0], Step::KeyDown(_, Key::ArrowRight)) && matches!(held[2], Step::KeyUp(_, Key::ArrowRight)));
    }

    #[test]
    fn waits_for_current_load_success_or_error() {
        let ctx = egui::Context::default();
        for state in [LoadState::Shown, LoadState::Error] {
            let mut script = Script { steps: parse("waitloaded; trace done"), ..Default::default() };
            let mut input = egui::RawInput::default();
            // A previous image having painted is not completion of the current load.
            script.after_frame(&ctx, true, LoadState::Pending);
            script.inject(&ctx, &mut input, None);
            assert_eq!(script.steps.len(), 2);
            script.after_frame(&ctx, true, state);
            script.inject(&ctx, &mut input, None);
            assert_eq!(script.steps.len(), 1);
            assert!(matches!(script.steps.front(), Some(Step::Trace(_))));
        }
    }
}
