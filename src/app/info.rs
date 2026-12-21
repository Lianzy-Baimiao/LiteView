//! 图片信息面板（I）：文件、尺寸、格式、EXIF；GPS 默认折叠。从左侧滑出，盖在图片上（右侧是鼠标常在的地方）；
//! 单击面板外（不拖动）、按 I 或 Esc 关掉。
//! 重命名（F2）：只选中主文件名，扩展名不变。

use std::path::{Path, PathBuf};

use egui::{Align2, Area, Id, Order, RichText, Stroke, vec2};

use super::{App, FileStamp};
use crate::decode::Info;
use crate::i18n::{fill, tr};
use crate::ui::{icons::Icon, theme, widgets};

pub(crate) struct InfoCache {
    path: PathBuf,
    rows: Vec<(&'static str, String)>,
    exif: Vec<(&'static str, String)>,
    gps: Option<String>,
}

pub(crate) struct Rename {
    pub path: PathBuf,
    pub text: String,
    pub focus: bool,
}

pub(crate) fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1048576.0 { format!("{:.1} MB", b / 1048576.0) } else { format!("{:.0} KB", (b / 1024.0).max(1.0)) }
}

/// delays：动图每帧的延时（静态图 None）
fn build(path: &Path, i: &Info, delays: Option<&[std::time::Duration]>, clipboard: bool) -> InfoCache {
    let t = tr();
    let mut rows = Vec::new();
    if !clipboard {
        rows.push((t.i_name, crate::natsort::file_name(path)));
        rows.push((t.i_folder, path.parent().map(|p| p.display().to_string()).unwrap_or_default()));
    }
    let mp = f64::from(i.width) * f64::from(i.height) / 1e6;
    rows.push((t.i_dims, format!("{} × {}（{mp:.1} MP）", i.width, i.height)));
    if i.file_size > 0 {
        rows.push((t.i_size, size_text(i.file_size)));
    }
    rows.push((t.i_format, format!("{}，{} bit × {}", i.format, i.bits, i.channels)));
    if let Some(delays) = delays {
        let ms: u128 = delays.iter().map(|d| d.as_millis()).sum();
        rows.push((t.i_frames, fill(t.i_frames_fmt, &[&delays.len(), &format!("{:.2}", ms as f64 / 1000.0)])));
    }
    if let Ok(m) = std::fs::metadata(path).and_then(|m| m.modified()) {
        rows.push((t.i_modified, chrono::DateTime::<chrono::Local>::from(m).format("%Y-%m-%d %H:%M:%S").to_string()));
    }
    let (exif, gps) = i.exif.as_deref().map(|e| parse_exif(e)).unwrap_or_default();
    InfoCache { path: path.to_path_buf(), rows, exif, gps }
}

fn parse_exif(raw: &[u8]) -> (Vec<(&'static str, String)>, Option<String>) {
    use exif::{In, Tag};
    let t = tr();
    let data = raw.strip_prefix(b"Exif\0\0").unwrap_or(raw).to_vec();
    let Ok(e) = exif::Reader::new().read_raw(data) else { return Default::default() };
    let get = |tag: Tag| e.get_field(tag, In::PRIMARY).map(|f| f.display_value().with_unit(&e).to_string().trim_matches('"').trim().to_owned());
    let mut out = Vec::new();
    let make = get(Tag::Make).unwrap_or_default();
    let model = get(Tag::Model).unwrap_or_default();
    let camera = if model.to_lowercase().starts_with(&make.to_lowercase()) { model } else { format!("{make} {model}").trim().to_owned() };
    for (label, value) in [
        (t.i_camera, Some(camera).filter(|s| !s.is_empty())),
        (t.i_lens, get(Tag::LensModel)),
        (t.i_aperture, get(Tag::FNumber)),
        (t.i_shutter, get(Tag::ExposureTime)),
        (t.i_iso, get(Tag::PhotographicSensitivity)),
        (t.i_focal, get(Tag::FocalLength)),
        (t.i_taken, get(Tag::DateTimeOriginal)),
    ] {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            out.push((label, v));
        }
    }
    let gps = match (get(Tag::GPSLatitude), get(Tag::GPSLongitude)) {
        (Some(la), Some(lo)) => Some(format!("{la} {}，{lo} {}", get(Tag::GPSLatitudeRef).unwrap_or_default(), get(Tag::GPSLongitudeRef).unwrap_or_default())),
        _ => None,
    };
    (out, gps)
}

/// 面板宽度
const INFO_W: f32 = 300.0;

impl App {
    /// 面板这一帧占了左边多宽（滑入 / 滑出时按进度）；不显示时为 0。窗口为它变大着时面板在图片外面，不占
    pub(crate) fn info_width(&self, ctx: &egui::Context) -> f32 {
        let shown = self.editor.is_none()
            && self.grown_box.is_none()
            && self.cur.as_ref().is_some_and(|c| c.loaded.as_ref().is_some_and(|l| l.is_ok()) || c.preview.is_some());
        if !shown {
            return 0.0;
        }
        INFO_W * ctx.animate_bool_with_time(Id::new("info-open"), self.info_open, 0.15)
    }

    /// was_open 是画布、工具栏处理本帧输入前的状态，用来区分「打开」与「点击外部关闭」。
    pub(crate) fn info_panel(&mut self, ctx: &egui::Context, was_open: bool) {
        let a = ctx.animate_bool_with_time(Id::new("info-open"), self.info_open, 0.15);
        if a <= 0.0 {
            return;
        }
        // 小窗口要先变大：这一帧先不画
        if !self.overlay_ready(ctx, super::frameless::Need::Info) {
            ctx.request_repaint();
            return;
        }
        let Some(cur) = &self.cur else { return };
        // 原图还在解时用预读缩略图带的信息，面板不闪
        let full = cur.loaded.as_ref().and_then(|l| l.as_ref().ok());
        let Some(info) = full.map(|d| &d.info).or(cur.preview.as_ref().map(|p| &p.info)) else { return };
        if self.info.as_ref().is_none_or(|c| c.path != cur.path) {
            let delays = full.and_then(|d| match &d.content {
                crate::decode::Content::Animation { delays, .. } => Some(delays.as_slice()),
                _ => None,
            });
            self.info = Some(build(&cur.path, info, delays, cur.clipboard));
        }
        let p = theme::palette(ctx);
        let w = INFO_W;
        let full = ctx.content_rect();
        let height = self.info_bottom(full) - full.top();
        let mut close = false;
        // 平时从窗口左边滑出、盖在图片上；窗口为它变大着时贴着图片左边（图片那块靠着屏幕左边、放不下时盖住图片一点），淡入
        let area = match self.grown_box {
            Some(b) => {
                let x = (b.left() - w).max(full.left());
                Area::new(Id::new("info")).order(Order::Foreground).fixed_pos(egui::pos2(x - 12.0 * (1.0 - a), full.top()))
            }
            None => Area::new(Id::new("info")).order(Order::Foreground).anchor(Align2::LEFT_TOP, vec2(-w * (1.0 - a), 0.0)),
        };
        let fade = self.grown_box.is_some();
        let panel = area.show(ctx, |ui| {
            if fade {
                ui.set_opacity(a);
            }
            egui::Frame::new().fill(p.surface).stroke(Stroke::new(1.0, p.divider)).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                ui.set_width(w - 32.0);
                ui.set_min_height(height - 34.0);
                ui.set_max_height(height - 34.0);
                let t = tr();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t.info).size(16.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = widgets::icon_button(ui, Icon::Close, t.close, "I", true).clicked();
                    });
                });
                ui.add_space(8.0);
                let Some(c) = &self.info else { return };
                // 窗口矮、EXIF 多时可以滚动（以前画到窗口下面就看不见了）
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, k: &str, v: &str| {
                        ui.label(RichText::new(k).color(p.text_weak).size(12.0));
                        ui.add(egui::Label::new(RichText::new(v).color(p.text)).wrap());
                        ui.add_space(6.0);
                    };
                    for (k, v) in &c.rows {
                        row(ui, k, v);
                    }
                    if !c.exif.is_empty() || c.gps.is_some() {
                        ui.separator();
                        ui.add_space(6.0);
                    }
                    for (k, v) in &c.exif {
                        row(ui, k, v);
                    }
                    if let Some(g) = &c.gps {
                        widgets::checkbox(ui, &mut self.show_gps, t.i_gps_show);
                        if self.show_gps {
                            row(ui, t.i_gps, g);
                        }
                    }
                });
            });
        });
        // 在各个控件处理点击之后统一关闭，图片、留白、工具栏都一样。
        // 打开按钮那一下不算外部点击；拖动图片、选择面板文字也不关。
        let outside = was_open && !self.window_op && ctx.input(|i| {
            i.pointer.button_clicked(egui::PointerButton::Primary)
                && i.pointer.interact_pos().is_some_and(|p| !panel.response.rect.contains(p))
        });
        if close || outside {
            self.info_open = false;
        }
    }

    pub(crate) fn start_rename(&mut self) {
        if self.rotation_save.is_some() || self.deleting_current() {
            return;
        }
        let Some(c) = self.cur.as_ref().filter(|c| !c.clipboard) else { return };
        let name = crate::natsort::file_name(&c.path);
        self.rename = Some(Rename { path: c.path.clone(), text: name, focus: true });
    }

    pub(crate) fn rename_ui(&mut self, ctx: &egui::Context) {
        if self.rename.is_none() {
            return;
        }
        if !self.overlay_ready(ctx, super::frameless::Need::Centered(super::frameless::DIALOG_ROOM)) {
            ctx.request_repaint();
            return;
        }
        let shell = self.modal(Id::new("rename"), ctx);
        let Some(r) = &mut self.rename else { return };
        let t = tr();
        let mut done = None;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(20)).corner_radius(egui::CornerRadius::same(8));
        let modal = shell.frame(frame).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(t.rename).size(16.0));
            ui.add_space(10.0);
            let out = egui::TextEdit::singleline(&mut r.text).desired_width(380.0).show(ui);
            if r.focus {
                r.focus = false;
                out.response.request_focus();
                // 只选中主文件名
                let stem = Path::new(&r.text).file_stem().map_or(0, |s| s.to_string_lossy().chars().count());
                let mut st = out.state;
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(stem))));
                st.store(ui.ctx(), out.response.id);
            }
            if out.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                done = Some(true);
            }
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::accent_button(ui, t.rename, false).clicked() {
                    done = Some(true);
                }
                if widgets::plain_button(ui, t.cancel).clicked() {
                    done = Some(false);
                }
            });
        });
        if done.is_none() && modal.should_close() {
            done = Some(false);
        }
        let Some(ok) = done else { return };
        let Some(r) = self.rename.take() else { return };
        if ok {
            self.do_rename(&r.path, r.text.trim());
        }
    }

    fn do_rename(&mut self, from: &Path, name: &str) {
        let to = match rename_file(from, name) {
            Ok(Some(to)) => to,
            Ok(None) => return,
            Err(e) => {
                self.show_toast(fill(tr().failed, &[&e]));
                return;
            }
        };
        if let Some(f) = self.folder.files.iter_mut().find(|p| p.as_path() == from) {
            *f = to.clone();
        }
        if let Some(c) = self.cur.as_mut().filter(|c| c.path == from) {
            c.path = to.clone();
            // 文件监听可能还在合并外部写入和改名通知。只搬移同一版本、同一解码方式的缓存。
            let stamp = FileStamp::read(&to);
            if stamp.is_some() && stamp == self.loader.file_stamp(from) && from.extension() == to.extension() {
                self.loader.renamed(from, &to);
            } else {
                self.loader.forget(from);
                self.reload_current();
            }
            self.remember_save(&to, stamp);
        } else {
            self.loader.forget(from);
        }
        self.info = None;
        self.title.clear();
    }
}

/// 改名（同一个文件夹里）。Ok(None)：名字不能用或没变，什么都不做；Err：说明为什么没改成。
/// 只改大小写（A.png → a.png）在 Windows、macOS 上也能改：新名字「已存在」的其实就是这个文件自己
fn rename_file(from: &Path, name: &str) -> Result<Option<std::path::PathBuf>, String> {
    let bad = name.is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']);
    if bad || Some(name) == from.file_name().and_then(|n| n.to_str()) {
        return Ok(None);
    }
    let to = from.with_file_name(name);
    // std::fs::rename 会盖掉已有的文件：别的文件占着这个名字时不改
    let itself = || matches!((std::fs::canonicalize(from), std::fs::canonicalize(&to)), (Ok(a), Ok(b)) if a == b);
    if to.exists() && !itself() {
        return Err(tr().name_exists.to_owned());
    }
    std::fs::rename(from, &to).map_err(|e| e.to_string())?;
    Ok(Some(to))
}

#[cfg(test)]
mod tests {
    #[test]
    fn renaming_only_changes_letter_case_or_refuses_to_overwrite() {
        let dir = std::env::temp_dir().join(format!("liteview-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("Photo.PNG");
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(dir.join("other.png"), b"b").unwrap();
        // 别的文件占着这个名字：不改，也不盖掉它
        assert!(super::rename_file(&a, "other.png").is_err());
        assert_eq!(std::fs::read(dir.join("other.png")).unwrap(), b"b");
        // 只改大小写：以前在 Windows 上提示「已有同名文件」
        let to = super::rename_file(&a, "photo.png").unwrap().unwrap();
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"photo.png".to_owned()), "{names:?}");
        assert!(!names.contains(&"Photo.PNG".to_owned()), "{names:?}");
        assert_eq!(std::fs::read(&to).unwrap(), b"a");
        assert_eq!(super::rename_file(&to, "photo.png").unwrap(), None, "same name: nothing to do");
        assert_eq!(super::rename_file(&to, "bad:name.png").unwrap(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rename_reloads_a_replacement_before_the_watcher_fires() {
        use crate::app::App;
        use crate::settings::Settings;
        use crate::viewer::loader::Loader;
        let dir = std::env::temp_dir().join(format!("liteview-rename-replaced-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.png");
        let dest = dir.join("new.png");
        image::RgbaImage::new(12, 8).save(&path).unwrap();
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, sort_explorer: false, preload: 0, ..Default::default() };
        let mut app = App::new(settings, Loader::new(1, Default::default(), 1 << 20), Default::default(), &ctx);
        let load = |app: &mut App| {
            let start = std::time::Instant::now();
            while app.current_info().is_none() {
                assert!(start.elapsed().as_secs() < 5);
                app.poll_loader(&ctx);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            app.current_info().unwrap().width
        };
        app.open_path(path.clone(), &ctx);
        assert_eq!(load(&mut app), 12);
        assert_eq!(app.loader.file_stamp(&path), super::FileStamp::read(&path));
        image::RgbaImage::new(250, 200).save(&path).unwrap();
        app.do_rename(&path, "new.png");
        assert_eq!(load(&mut app), 250);
        assert_eq!(app.folder.current(), Some(dest.as_path()));
        std::fs::remove_file(dest).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn exif_fields() {
        // TIFF 头 + IFD0 一项：Make = "Canon"
        let raw = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x0F\0\x02\0\0\0\x06\0\0\0\x1A\0\0\0\0Canon\0";
        let (rows, gps) = super::parse_exif(raw);
        assert!(rows.iter().any(|(_, v)| v == "Canon"), "{rows:?}");
        assert!(gps.is_none());
        assert_eq!(super::size_text(2 * 1048576 + 300_000), "2.3 MB");
    }
}
