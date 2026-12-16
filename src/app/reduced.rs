//! 独立于可编辑图像的错误页预览。切图后取消旧请求，系统解码结束前不再启动第二个。
use std::path::Path;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};

use crate::{i18n::tr, ui::widgets};

#[derive(Default)]
pub(super) struct Preview {
    job: Option<Job>,
    texture: Option<egui::TextureHandle>,
    failed: bool,
}

struct Job {
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<Option<egui::ColorImage>>,
}

impl Preview {
    pub fn reset(&mut self) {
        self.texture = None;
        self.failed = false;
        if let Some(job) = &self.job {
            job.cancelled.store(true, Ordering::Relaxed);
        }
    }

    pub fn controls(&mut self, ui: &mut egui::Ui, path: &Path) {
        if self.job.is_some() {
            ui.spinner();
        } else if self.failed {
            ui.label(tr().reduced_failed);
        } else if widgets::accent_button(ui, tr().reduced_load, false).clicked() {
            let path = path.to_owned();
            let ctx = ui.ctx().clone();
            let (tx, result) = mpsc::channel();
            let cancelled = Arc::new(AtomicBool::new(false));
            let stop = cancelled.clone();
            let worker = std::thread::Builder::new().name("reduced-preview".into()).spawn(move || {
                let started = std::time::Instant::now();
                let image = std::panic::catch_unwind(|| crate::decode::reduced::read(&path, &stop)).ok().and_then(Result::ok);
                let pixels = image.filter(|_| !stop.load(Ordering::Relaxed)).map(|i| {
                    log::info!("缩小预览 {} × {}，耗时 {} ms", i.width(), i.height(), started.elapsed().as_millis());
                    egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i)
                });
                let _ = tx.send(pixels);
                ctx.request_repaint();
            });
            if worker.is_ok() {
                self.job = Some(Job { cancelled, result });
            } else {
                self.failed = true;
            }
            ui.ctx().request_repaint();
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.job {
            let image = match job.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => None,
            };
            if !job.cancelled.load(Ordering::Relaxed) {
                self.texture = image.map(|pixels| ctx.load_texture("reduced-preview", pixels, egui::TextureOptions::LINEAR));
                self.failed = self.texture.is_none();
            }
            self.job = None;
        }
    }

    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect, w: u32, h: u32) -> bool {
        let Some(tex) = &self.texture else { return false };
        let size = tex.size_vec2();
        let scale = (rect.width() / size.x).min(rect.height() / size.y);
        let bounds = egui::Rect::from_center_size(rect.center(), size * scale);
        let painter = ui.painter_at(rect);
        painter.image(tex.id(), bounds, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        let label = format!("{} · {w} × {h}", tr().reduced_label);
        let galley = painter.layout_no_wrap(label, egui::FontId::proportional(13.0), egui::Color32::WHITE);
        let at = rect.left_top() + egui::vec2(12.0, 12.0);
        painter.rect_filled(egui::Rect::from_min_size(at, galley.size()).expand(5.0), 4.0, egui::Color32::from_black_alpha(180));
        painter.galley(at, galley, egui::Color32::WHITE);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_rejects_an_already_queued_preview() {
        let (tx, result) = mpsc::channel();
        let job = Job { cancelled: Arc::new(AtomicBool::new(false)), result };
        let mut preview = Preview { job: Some(job), ..Default::default() };
        tx.send(Some(egui::ColorImage::filled([2, 2], egui::Color32::RED))).unwrap();
        preview.reset();
        preview.poll(&egui::Context::default());
        assert!(preview.job.is_none() && preview.texture.is_none() && !preview.failed);
    }
}
