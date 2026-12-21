//! Folder strip thumbnails: lazy worker, one result in flight, bounded GPU cache.
//! The main-image loader owns navigation; these textures are never main previews.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

pub const CACHE_BYTES: usize = 4 * 1024 * 1024;
pub const CACHE_ITEMS: usize = 24;
const HIDDEN_TTL: std::time::Duration = std::time::Duration::from_secs(15);

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Stats {
    pub bytes: usize,
    pub entries: usize,
    pub decoded: u64,
    pub failed: u64,
    pub hits: u64,
    pub workers_started: u64,
    pub pending: usize,
    pub decode_us: u64,
}

#[derive(Clone)]
struct Job {
    path: PathBuf,
    size: [u32; 2],
    generation: u64,
}

struct Done {
    job: Job,
    image: Result<image::RgbaImage, crate::decode::Error>,
    micros: u64,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    busy: Option<Job>,
    done: Option<Done>,
    allowed: bool,
    stopped: bool,
    generation: u64,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
}

struct Worker {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

impl Worker {
    fn start(ctx: egui::Context, generation: u64) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        shared.queue.lock().expect("thumbnail queue").generation = generation;
        let worker = shared.clone();
        let thread = std::thread::Builder::new().name("thumbnails".into()).spawn(move || {
            lower_priority();
            // Decode helpers use Rayon. Keep thumbnail work off the global pool.
            let pool = rayon::ThreadPoolBuilder::new().num_threads(1).thread_name(|_| "thumbnail-pixels".into()).start_handler(|_| lower_priority()).build();
            loop {
                let job = {
                    let mut q = worker.queue.lock().expect("thumbnail queue");
                    loop {
                        if q.stopped {
                            drop(q);
                            ctx.request_repaint();
                            return;
                        }
                        // A result must be consumed before another decode can start.
                        if q.allowed && q.done.is_none()
                            && let Some(job) = q.jobs.pop_front()
                        {
                            q.busy = Some(job.clone());
                            break job;
                        }
                        q = worker.wake.wait(q).expect("thumbnail queue");
                    }
                };
                let start = Instant::now();
                let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &pool {
                    Ok(pool) => pool.install(|| crate::decode::thumbnail::decode_file(&job.path, job.size)),
                    Err(_) => Err(crate::decode::Error::Unsupported),
                })).unwrap_or_else(|_| Err(crate::decode::Error::Corrupt("thumbnail decoder panicked".into())));
                let micros = start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
                let mut q = worker.queue.lock().expect("thumbnail queue");
                q.busy = None;
                if !q.stopped && job.generation == q.generation {
                    q.done = Some(Done { job, image, micros });
                    ctx.request_repaint();
                }
            }
        })?;
        Ok(Self { shared, thread })
    }

    fn stop(&self) {
        let mut q = self.shared.queue.lock().expect("thumbnail queue");
        q.stopped = true;
        q.jobs.clear();
        q.done = None;
        self.shared.wake.notify_one();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Never block the UI waiting for a third-party decoder to finish.
        self.stop();
    }
}

fn lower_priority() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

struct Entry {
    texture: Option<egui::TextureHandle>,
    bytes: usize,
    used: u64,
}

/// No thread, image allocation or file access until the first allowed request.
#[derive(Default)]
pub struct Thumbnails {
    cache: HashMap<PathBuf, Entry>,
    worker: Option<Worker>,
    wanted: Vec<PathBuf>,
    directory: Option<PathBuf>,
    size: [u32; 2],
    generation: u64,
    clock: u64,
    visible: bool,
    release_at: Option<Instant>,
    allowed: bool,
    request_allowed: bool,
    stats: Stats,
    batch_started: Option<Instant>,
}

impl Thumbnails {
    /// Main decode/preload takes priority over starting another thumbnail.
    pub fn set_allowed(&mut self, allowed: bool) {
        if self.allowed == allowed {
            return;
        }
        self.allowed = allowed;
        if self.visible && self.request_allowed && let Some(w) = &self.worker {
            let mut q = w.shared.queue.lock().expect("thumbnail queue");
            q.allowed = allowed;
            if allowed && !q.jobs.is_empty() {
                w.shared.wake.notify_one();
            }
        }
    }

    pub fn set_visible(&mut self, paths: &[PathBuf], size: [u32; 2], ctx: &egui::Context, allow_decode: bool) {
        let size = [size[0].clamp(1, 192), size[1].clamp(1, 144)];
        self.release_at = None;
        let paths = &paths[..paths.len().min(CACHE_ITEMS)];
        if self.visible && self.size == size && self.wanted == paths && self.wanted.iter().all(|p| self.cache.contains_key(p)) {
            return;
        }
        let directory = paths.first().and_then(|p| p.parent()).map(Path::to_path_buf);
        if self.size != size || self.directory != directory {
            self.cancel();
            self.cache.clear();
            self.stats.bytes = 0;
            self.directory = directory;
            self.size = size;
            self.wanted.clear();
        }
        if !self.visible || self.wanted != paths {
            let hits = paths.iter().filter(|p| self.cache.contains_key(*p)).count();
            self.stats.hits += hits as u64;
            self.batch_started = Some(Instant::now());
            log::debug!("thumbnail request items={} cached={hits}", paths.len());
            paths.clone_into(&mut self.wanted);
        }
        self.visible = true;
        self.request_allowed = allow_decode;
        self.clock = self.clock.wrapping_add(1);
        for p in &self.wanted {
            if let Some(e) = self.cache.get_mut(p) {
                e.used = self.clock;
            }
        }
        self.reap();
        let missing: Vec<_> = self.wanted.iter().filter(|p| !self.cache.contains_key(*p)).cloned().collect();
        if self.worker.is_none() && self.allowed && allow_decode && !missing.is_empty() {
            match Worker::start(ctx.clone(), self.generation) {
                Ok(worker) => {
                    self.worker = Some(worker);
                    self.stats.workers_started += 1;
                }
                Err(e) => {
                    log::warn!("Cannot start thumbnail worker: {e}");
                    for path in missing {
                        self.insert(path, None, 0);
                    }
                    return;
                }
            }
        }
        if let Some(w) = &self.worker {
            let mut q = w.shared.queue.lock().expect("thumbnail queue");
            // An old stopped worker must finish before a new one is started.
            if q.stopped {
                // Its final wakeup can arrive before JoinHandle::is_finished.
                // Keep a visible request alive until reap can replace it.
                if self.allowed && allow_decode && !missing.is_empty() {
                    ctx.request_repaint_after(std::time::Duration::from_millis(20));
                }
                return;
            }
            q.allowed = self.allowed && allow_decode;
            q.jobs = missing.into_iter().filter(|p| {
                !q.busy.as_ref().is_some_and(|j| &j.path == p && j.generation == self.generation)
                    && !q.done.as_ref().is_some_and(|d| &d.job.path == p && d.job.generation == self.generation)
            }).map(|path| Job { path, size, generation: self.generation }).collect();
            if q.allowed && !q.jobs.is_empty() && q.busy.is_none() && q.done.is_none() {
                w.shared.wake.notify_one();
            }
        }
        self.finish_batch();
    }

    pub fn texture(&mut self, path: &Path) -> Option<egui::TextureHandle> {
        let entry = self.cache.get_mut(path)?;
        entry.used = self.clock;
        entry.texture.clone()
    }

    pub fn pending(&self, path: &Path) -> bool {
        !self.cache.contains_key(path)
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.reap();
        if !self.visible {
            return;
        }
        let done = self.worker.as_ref().and_then(|w| w.shared.queue.lock().expect("thumbnail queue").done.take());
        let Some(done) = done else { return };
        if done.job.generation == self.generation && self.visible && self.wanted.contains(&done.job.path) {
            self.stats.decoded += 1;
            self.stats.decode_us += done.micros;
            let (texture, bytes) = match done.image {
                Ok(img) => {
                    let bytes = img.len();
                    let pixels = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    // Backend takes the image delta this frame; no CPU copy retained here.
                    (Some(ctx.load_texture("folder-thumbnail", pixels, egui::TextureOptions::LINEAR)), bytes)
                }
                Err(_) => {
                    self.stats.failed += 1;
                    (None, 0)
                }
            };
            log::debug!("thumbnail decoded {} {:.3} ms bytes={bytes}", done.job.path.display(), done.micros as f64 / 1000.0);
            self.insert(done.job.path, texture, bytes);
            self.finish_batch();
        }
        // set_visible later this frame rebuilds the latest queue before waking it.
    }

    fn insert(&mut self, path: PathBuf, texture: Option<egui::TextureHandle>, bytes: usize) {
        if let Some(old) = self.cache.remove(&path) {
            self.stats.bytes -= old.bytes;
        }
        while self.cache.len() >= CACHE_ITEMS || self.stats.bytes + bytes > CACHE_BYTES {
            let victim = self.cache.iter().min_by_key(|(p, e)| (self.wanted.contains(p), e.used)).map(|(p, _)| p.clone());
            let Some(victim) = victim else { break };
            if let Some(old) = self.cache.remove(&victim) {
                self.stats.bytes -= old.bytes;
            }
        }
        if bytes <= CACHE_BYTES {
            self.stats.bytes += bytes;
            self.cache.insert(path, Entry { texture, bytes, used: self.clock });
        }
    }

    fn finish_batch(&mut self) {
        if self.wanted.iter().all(|p| self.cache.contains_key(p))
            && let Some(start) = self.batch_started.take()
        {
            log::debug!("thumbnail batch ready {:.3} ms items={} cache_bytes={} cache_entries={}", start.elapsed().as_secs_f64() * 1000.0, self.wanted.len(), self.stats.bytes, self.cache.len());
        }
    }

    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.batch_started = None;
        if let Some(w) = &self.worker {
            let mut q = w.shared.queue.lock().expect("thumbnail queue");
            q.generation = self.generation;
            q.jobs.clear();
            q.done = None;
            q.allowed = false;
        }
    }

    fn end_request(&mut self) {
        self.cancel();
        self.visible = false;
        self.wanted.clear();
    }

    /// Hide cancels queued work while keeping a small cache for the next hover.
    pub fn hide(&mut self, ctx: &egui::Context) {
        if self.visible {
            self.end_request();
            if self.worker.is_some() || !self.cache.is_empty() {
                self.release_at = Some(Instant::now() + HIDDEN_TTL);
            }
        }
        if let Some(deadline) = self.release_at {
            if let Some(left) = deadline.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(left);
            } else {
                self.clear();
            }
        }
    }

    /// Disabling releases all textures and tells the lazy worker to exit.
    pub fn clear(&mut self) {
        if self.visible {
            self.end_request();
        }
        self.release_at = None;
        self.cache.clear();
        self.stats.bytes = 0;
        self.directory = None;
        if let Some(w) = &self.worker {
            w.stop();
        }
        self.reap();
    }

    fn reap(&mut self) {
        if self.worker.as_ref().is_some_and(|w| w.thread.is_finished()) {
            self.worker = None;
        }
    }

    pub fn invalidate(&mut self, path: &Path) {
        if let Some(e) = self.cache.remove(path) {
            self.stats.bytes -= e.bytes;
        }
        // File notifications are infrequent; a generation change also rejects a
        // busy task that read the old contents just before the notification.
        self.cancel();
    }

    pub fn stats(&self) -> Stats {
        let mut stats = self.stats.clone();
        stats.entries = self.cache.len();
        stats.pending = self.worker.as_ref().map_or(0, |w| {
            let q = w.shared.queue.lock().expect("thumbnail queue");
            q.jobs.len() + usize::from(q.busy.is_some()) + usize::from(q.done.is_some())
        });
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Images(PathBuf);
    impl Images {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!("liteview-thumbnails-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn add(&self, name: &str, color: [u8; 4]) -> PathBuf {
            let path = self.0.join(name);
            image::RgbaImage::from_pixel(20, 10, image::Rgba(color)).save(&path).unwrap();
            path
        }
    }
    impl Drop for Images {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    fn ready(t: &mut Thumbnails, ctx: &egui::Context, paths: &[PathBuf]) {
        let start = Instant::now();
        loop {
            crate::ui::test_frame(ctx, egui::RawInput::default(), |_| {
                t.poll(ctx);
                t.set_visible(paths, [96, 72], ctx, true);
            });
            if paths.iter().all(|p| !t.pending(p)) { break; }
            assert!(start.elapsed() < Duration::from_secs(10), "thumbnail did not complete");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn disabled_or_paused_does_not_read_images_or_start_a_worker() {
        let mut t = Thumbnails::default();
        let ctx = egui::Context::default();
        let paths = [PathBuf::from("missing.png")];
        t.set_visible(&paths, [96, 72], &ctx, true);
        assert_eq!(t.stats().workers_started, 0);
        assert_eq!(t.stats().decoded, 0);
        t.clear();
        assert_eq!(t.stats().bytes, 0);
    }

    #[test]
    fn reopening_while_a_stopped_worker_exits_schedules_a_retry_but_disabled_does_not() {
        let files = Images::new();
        let paths = [files.add("a.png", [1, 2, 3, 255])];
        let ctx = egui::Context::default();
        let mut t = Thumbnails::default();
        // Hold the old thread after its last wakeup and before it returns. This
        // makes the stopped-but-not-finished interval deterministic.
        let (finish, waiting) = std::sync::mpsc::channel::<()>();
        t.worker = Some(Worker {
            shared: Arc::new(Shared::default()),
            thread: std::thread::spawn(move || { let _ = waiting.recv(); }),
        });
        t.clear();
        t.set_allowed(true);
        let mut delay = Duration::MAX;
        // Drain egui's initial repaints so only the strip's retry remains.
        for _ in 0..4 {
            let out = crate::ui::test_frame(&ctx, egui::RawInput::default(), |_| t.set_visible(&paths, [96, 72], &ctx, true));
            delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert!(delay <= Duration::from_millis(50), "visible strip has no timely retry: {delay:?}");
        assert_eq!(t.stats().workers_started, 0);
        for _ in 0..4 {
            let out = crate::ui::test_frame(&ctx, egui::RawInput::default(), |_| t.clear());
            delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert_eq!(delay, Duration::MAX, "disabled strip keeps polling");

        finish.send(()).unwrap();
        let start = Instant::now();
        while !t.worker.as_ref().unwrap().thread.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(5), "old worker did not exit");
            std::thread::yield_now();
        }
        ready(&mut t, &ctx, &paths);
        assert!(t.texture(&paths[0]).is_some());
        assert_eq!(t.stats().workers_started, 1);
    }

    #[test]
    fn hidden_strip_releases_cache_and_restarts_on_demand() {
        let files = Images::new();
        let paths = [files.add("idle.png", [3, 2, 1, 255])];
        let ctx = egui::Context::default();
        let mut t = Thumbnails::default();
        t.set_allowed(true);
        ready(&mut t, &ctx, &paths);
        t.hide(&ctx);
        assert!(t.stats().bytes > 0);
        t.release_at = Some(Instant::now() - Duration::from_secs(1));
        t.hide(&ctx);
        assert_eq!(t.stats().bytes, 0);
        assert!(t.release_at.is_none());
        ready(&mut t, &ctx, &paths);
        assert_eq!(t.stats().workers_started, 2);
        assert_eq!(t.stats().decoded, 2);
    }

    #[test]
    fn rehover_uses_cache_and_invalidation_refreshes_the_image() {
        let files = Images::new();
        let a = files.add("a.png", [255, 0, 0, 255]);
        let ctx = egui::Context::default();
        let mut t = Thumbnails::default();
        t.set_allowed(true);
        ready(&mut t, &ctx, std::slice::from_ref(&a));
        let old = t.texture(&a).unwrap().id();
        assert_eq!(t.stats().decoded, 1);
        t.hide(&ctx);
        ready(&mut t, &ctx, std::slice::from_ref(&a));
        assert_eq!(t.stats().decoded, 1);
        assert_eq!(t.texture(&a).unwrap().id(), old);
        files.add("a.png", [0, 0, 255, 255]);
        t.invalidate(&a);
        ready(&mut t, &ctx, std::slice::from_ref(&a));
        assert_eq!(t.stats().decoded, 2);
        assert_ne!(t.texture(&a).unwrap().id(), old);
        t.clear();
        assert_eq!(t.stats().bytes, 0);
        assert!(t.texture(&a).is_none());
    }

    #[test]
    fn many_images_keep_only_a_bounded_cache_and_errors_do_not_retry() {
        let files = Images::new();
        let ctx = egui::Context::default();
        let mut t = Thumbnails::default();
        t.set_allowed(true);
        for i in 0..30 {
            let path = files.add(&format!("{i}.png"), [i, 0, 0, 255]);
            ready(&mut t, &ctx, &[path]);
            assert!(t.stats().entries <= CACHE_ITEMS);
            assert!(t.stats().bytes <= CACHE_BYTES);
        }
        let broken = files.0.join("broken.png");
        std::fs::write(&broken, b"broken").unwrap();
        ready(&mut t, &ctx, std::slice::from_ref(&broken));
        assert!(t.texture(&broken).is_none());
        let decoded = t.stats().decoded;
        ready(&mut t, &ctx, &[broken]);
        assert_eq!(t.stats().decoded, decoded);
        assert_eq!(t.stats().failed, 1);
    }
}
