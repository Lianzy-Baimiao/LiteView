//! 后台解码：两个解码线程。当前要看的图排在最前面，前后几张在空闲时一张一张预读（内存峰值低）。
//! 每张图解码后按窗口大小缩好一张缩略图，直接交给显卡（内存里不留像素）；按窗口大小看图时只用它。
//! 原图像素只在要用时才留（放大到缩略图不够清楚、编辑、复制、另存为：`want_full`），换图后放掉。
//! 只保留当前图和前后几张，超出上限时先丢最远的。

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use crate::decode::{self, Content, Decoded, Error, FileStamp, Info, Options};
use crate::settings::FitMode;
use crate::viewer::texture::{exact_fits, exact_size, exact_source, resample};
use crate::viewer::view::View;

pub type Loaded = Result<Arc<Decoded>, Error>;

/// 新打开的图怎么显示（预读的缩略图按它缩小）
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub fit: FitMode,
    /// 画布大小（逻辑像素）
    pub canvas: egui::Vec2,
    pub ppp: f32,
    pub max_side: u32,
}

/// 缩略图：zoom 是按 Target 适应窗口的比例，tex 就是这个比例下准确缩小的结果（只在显卡上）
pub struct Preview {
    pub info: Info,
    pub zoom: f32,
    pub size: [u32; 2],
    pub tex: egui::TextureHandle,
}

impl Preview {
    /// 显卡上的大小（核显时用的是共享内存，也算进缓存上限）
    fn bytes(&self) -> usize {
        self.size[0] as usize * self.size[1] as usize * 4
    }
}

/// 打开时就按原图显示、太大放不进一张纹理、动图：不做缩略图。
fn preview_size(d: &Decoded, target: &Target) -> Option<(f32, u32, u32)> {
    let Content::Still { image, .. } = &d.content else { return None };
    let (w, h) = image.dimensions();
    if (w, h) != (d.info.width, d.info.height) {
        return None;
    }
    let zoom = View::fit_zoom(target.fit, target.canvas, target.ppp, egui::vec2(w as f32, h as f32));
    let (tw, th) = exact_size(w, h, zoom);
    (zoom < 0.999 && exact_fits(tw, th, target.max_side)).then_some((zoom, tw, th))
}

fn upload_preview(info: Info, src: &image::RgbaImage, (zoom, w, h): (f32, u32, u32), ctx: &egui::Context) -> Preview {
    let pixels = resample(src, w, h);
    let tex = ctx.load_texture("preview", pixels, egui::TextureOptions::LINEAR);
    Preview { info, zoom, size: [w, h], tex }
}

fn make_preview(d: &Decoded, target: &Target, ctx: &egui::Context) -> Option<Preview> {
    let size @ (_, tw, th) = preview_size(d, target)?;
    let Content::Still { image, levels } = &d.content else { return None };
    // 与显示时准确缩小用同一级源、同一个算法：比例对上时和换上原图后算出来的一样
    let all: Vec<&image::RgbaImage> = std::iter::once(&**image).chain(levels.iter().map(|l| &**l)).collect();
    let sizes: Vec<_> = all.iter().map(|l| l.dimensions()).collect();
    Some(upload_preview(d.info.clone(), all[exact_source(&sizes, tw, th)], size, ctx))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// 正在看的图：随时可以开始
    Current,
    /// 留着原图、还没有按这个窗口做的缩略图：从内存里的原图缩小，然后放掉原图
    Shrink,
    /// 预读：同时只解一张，且要等当前图解完
    Preload,
}

struct Job {
    path: PathBuf,
    kind: Kind,
    /// Shrink 用的原图
    decoded: Option<Arc<Decoded>>,
    cancelled: AtomicBool,
    /// 放大、复制或编辑时，正在解码的任务也可以升级为保留原图。
    want_full: AtomicBool,
    /// 原始大小预读扣除当前图和优先级更高的邻图后，还可用的字节数。
    original_budget: Option<usize>,
}

impl Job {
    fn new(path: PathBuf, kind: Kind, decoded: Option<Arc<Decoded>>) -> Self {
        Self { path, kind, decoded, cancelled: AtomicBool::new(false), want_full: AtomicBool::new(false), original_budget: None }
    }

    fn active(&self) -> bool {
        !self.cancelled.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    /// 解码中或已完成等界面取走。用任务本身区分同一路径的不同请求。
    busy: Vec<Arc<Job>>,
    stopped: bool,
    target: Option<Target>,
}

impl Queue {
    /// 这一版文件已经在排队解码、或解码中（缩小不算）
    fn decoding(&self, path: &Path) -> Option<&Job> {
        self.jobs.iter().chain(self.busy.iter().map(Arc::as_ref)).find(|job| job.path == path && job.kind != Kind::Shrink && job.active())
    }

    fn cancel(&mut self, discard: impl Fn(&Job) -> bool) {
        self.jobs.retain(|j| !discard(j));
        for job in &self.busy {
            if discard(job) {
                job.cancelled.store(true, Ordering::Relaxed);
            }
        }
    }

    /// 下一个能开始的任务：当前图随时；缩小在没有别的后台任务时；预读在什么都不忙时
    fn take(&mut self) -> Option<Arc<Job>> {
        let background = self.busy.iter().any(|b| b.kind != Kind::Current);
        let find = |k: Kind| self.jobs.iter().position(|j| j.kind == k);
        let i = find(Kind::Current)
            .or_else(|| if background { None } else { find(Kind::Shrink) })
            .or_else(|| if self.busy.is_empty() { find(Kind::Preload) } else { None })?;
        let job = Arc::new(self.jobs.remove(i)?);
        self.busy.push(job.clone());
        Some(job)
    }
}

struct Shared {
    queue: Mutex<Queue>,
    cv: Condvar,
    ctx: Mutex<Option<egui::Context>>,
    opts: Mutex<Options>,
}

/// 解码线程交回的结果
struct Done {
    job: Arc<Job>,
    output: Output,
}

#[derive(Default)]
struct Output {
    stamp: Option<FileStamp>,
    /// 仅预览时在工作线程放掉原图，错误仍交给界面。
    full: Option<Loaded>,
    /// 超出解码预算时，能否在错误页手动加载只读预览。
    can_preview: bool,
    /// 缩略图是按哪个 Target 做的（None = 还不知道窗口大小，没做）
    evaluated: Option<Target>,
    preview: Option<Arc<Preview>>,
}

fn work(job: &Job, target: Option<Target>, ctx: Option<&egui::Context>, opts: &Options) -> Output {
    let mut output = Output::default();
    if !job.active() {
        return output;
    }
    if job.kind == Kind::Shrink {
        output.shrink(job, target, ctx);
        return output;
    }
    // 首图与窗口初始化并行，窗口建立后才启用 JPEG 流内取消。
    let budget = job.original_budget.filter(|_| target.is_some_and(|t| t.fit == FitMode::Actual));
    let (decoded, stamp) = match decode::read_pixels(&job.path, opts, &job.cancelled, target.is_some(), budget) {
        Some(Ok(d)) => d,
        Some(Err(failure)) => return Output { full: Some(Err(failure.error)), can_preview: failure.can_preview, ..Default::default() },
        None => return output,
    };
    output.stamp = stamp;
    if opts.pyramid && !job.want_full.load(Ordering::Relaxed)
        && let (Some(t), Some(ctx)) = (target, ctx)
        && let Some(size @ (_, w, h)) = preview_size(&decoded, &t)
        && let Content::Still { image, .. } = decoded.content
    {
        if let Some(src) = decode::preview_source(image, decoded.info.translucent, w, h, &job.cancelled) {
            output.preview = Some(Arc::new(upload_preview(decoded.info, &src, size, ctx)));
            output.evaluated = Some(t);
        }
        return output;
    }
    output.full = Some(Ok(Arc::new(decoded.with_levels(opts))));
    if job.active() {
        output.shrink(job, target, ctx);
    }
    output
}

impl Output {
    /// 只缩小的任务复用已有原图。窗口大小还不知道时留给后续任务。
    fn shrink(&mut self, job: &Job, target: Option<Target>, ctx: Option<&egui::Context>) {
        let decoded = job.decoded.as_ref().or_else(|| self.full.as_ref()?.as_ref().ok());
        if let (Some(d), Some(t), Some(ctx)) = (decoded, target, ctx) {
            self.evaluated = Some(t);
            self.preview = make_preview(d, &t, ctx).map(Arc::new);
        }
    }
}

fn worker(shared: &Shared, tx: &Sender<Done>) {
    loop {
        let (job, target) = {
            let mut q = shared.queue.lock().expect("lock");
            loop {
                if q.stopped {
                    return;
                }
                if let Some(job) = q.take() {
                    break (job, q.target);
                }
                q = shared.cv.wait(q).expect("lock");
            }
        };
        let opts = *shared.opts.lock().expect("lock");
        let ctx = shared.ctx.lock().expect("lock").clone();
        let t = Instant::now();
        // 解码 / 缩小时 panic 只算这张图坏了；线程不能死，否则任务一直占着位置
        let output = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&job, target, ctx.as_ref(), &opts))).unwrap_or_else(|_| match job.kind {
            Kind::Shrink => Output { evaluated: target, ..Default::default() },
            _ => Output { full: Some(Err(Error::Corrupt("decoder panicked".into()))), ..Default::default() },
        });
        log::debug!("{:?} {} 用时 {:.1} ms", job.kind, job.path.display(), t.elapsed().as_secs_f64() * 1000.0);
        // 界面取走结果时才算完成（busy 里一直留着），所以同一张不会被重复解码
        if tx.send(Done { job, output }).is_err() {
            return;
        }
        if let Some(ctx) = &ctx {
            ctx.request_repaint();
        }
    }
}
#[derive(Default)]
struct Entry {
    stamp: Option<FileStamp>,
    /// 完整解码（或打不开的原因）
    full: Option<Loaded>,
    can_preview: bool,
    // 编辑或窗口缩放时，界面可能比缓存更晚放下原图。只记住预览来源，不延长像素的寿命。
    preview_source: std::sync::Weak<Decoded>,
    preview: Option<Arc<Preview>>,
    /// 缩略图按哪个 Target 判断过（判断过但不适用时 preview 是 None）
    evaluated: Option<Target>,
}

impl Entry {
    fn bytes(&self) -> usize {
        let full = self.full.as_ref().and_then(|f| f.as_ref().ok()).map_or(0, |d| d.bytes());
        full + self.preview.as_ref().map_or(0, |p| p.bytes())
    }

    /// 切过来能马上显示：有原图，或有按当前窗口做的缩略图
    fn ready_for(&self, target: Option<Target>) -> bool {
        self.full.is_some() || (self.preview.is_some() && self.evaluated == target)
    }
}

pub struct Loader {
    shared: Arc<Shared>,
    rx: Receiver<Done>,
    cache: HashMap<PathBuf, Entry>,
    current: Option<PathBuf>,
    /// 预读的前后几张，按顺序（越靠前越先保留）
    neighbors: Vec<PathBuf>,
    target: Option<Target>,
    budget: usize,
    /// 收到了新结果，下次 poll 时整理缓存
    dirty: bool,
    /// 收到了结果（解码线程空出来了）：`wake` 时叫醒解码线程
    wake_pending: bool,
    /// 当前图要留原图（放大、编辑、复制要用）；换图后清掉
    pinned: Option<PathBuf>,
}

impl Loader {
    /// Optional folder thumbnails yield to both main decode and neighbor preload.
    pub fn background_idle(&self) -> bool {
        let q = self.shared.queue.lock().expect("lock");
        q.busy.is_empty() && q.jobs.is_empty()
    }

    pub fn new(threads: usize, opts: Options, budget: usize) -> Self {
        let (tx, rx) = channel();
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            cv: Condvar::new(),
            ctx: Mutex::new(None),
            opts: Mutex::new(opts),
        });
        for i in 0..threads {
            let (shared, tx) = (shared.clone(), tx.clone());
            std::thread::Builder::new().name(format!("decode-{i}")).spawn(move || worker(&shared, &tx)).expect("spawn decode thread");
        }
        Self { shared, rx, cache: HashMap::new(), current: None, neighbors: Vec::new(), target: None, budget, dirty: false, wake_pending: false, pinned: None }
    }

    /// 界面建好后告诉解码线程，解完时让界面重绘
    pub fn set_context(&self, ctx: egui::Context) {
        *self.shared.ctx.lock().expect("lock") = Some(ctx);
    }

    pub fn set_budget(&mut self, bytes: usize) {
        self.budget = bytes;
        self.trim();
        self.shared.cv.notify_all();
    }

    pub fn set_options(&self, opts: Options) {
        *self.shared.opts.lock().expect("lock") = opts;
    }

    /// 窗口大小 / 显示方式：之后预读的缩略图按它做
    pub fn set_target(&mut self, target: Target) {
        if self.target != Some(target) {
            let fit_changed = self.target.map(|t| t.fit) != Some(target.fit);
            self.target = Some(target);
            let mut queue = self.shared.queue.lock().expect("lock");
            queue.target = Some(target);
            if fit_changed {
                self.update_preload_budget(&mut queue);
            }
        }
    }

    /// 把解码线程送回来的结果收进缓存；返回收到新图或错误的路径
    fn drain(&mut self) -> Vec<PathBuf> {
        let mut done = Vec::new();
        let mut any = false;
        while let Ok(d) = self.rx.try_recv() {
            any = true;
            let mut q = self.shared.queue.lock().expect("lock");
            q.busy.retain(|job| !Arc::ptr_eq(job, &d.job));
            drop(q);
            if !d.job.active() {
                continue;
            }
            let path = &d.job.path;
            let output = d.output;
            if d.job.kind != Kind::Shrink && output.full.is_none() {
                // 预算跳过、或预览刚完成时窗口大小或原图需求发生了变化。
                let stale = output.preview.is_none() || output.evaluated != self.target;
                if self.current.as_ref() == Some(path) && (stale || self.pinned.as_ref() == Some(path)) {
                    self.decode_now(path);
                }
                if output.preview.is_none() {
                    continue;
                }
            }
            let entry = if d.job.kind == Kind::Shrink {
                let Some(entry) = self.cache.get_mut(path) else { continue };
                entry
            } else {
                done.push(path.clone());
                let entry = self.cache.entry(path.clone()).or_default();
                entry.stamp = output.stamp;
                entry
            };
            if output.evaluated.is_some() {
                entry.evaluated = output.evaluated;
                entry.preview = output.preview;
            }
            if let Some(full) = output.full {
                entry.can_preview = output.can_preview;
                entry.full = Some(full);
            }
            self.dirty = true;
        }
        // 不在这里唤醒解码线程：先整理缓存（排好缩小任务）、界面也换下不要的原图后再唤醒（`wake`），
        // 否则下一张预读会抢在原图放掉之前开始
        self.wake_pending |= any;
        done
    }

    /// 要看这一张：有原图就返回；有按当前窗口做的缩略图就不解码（显示它就够了）；
    /// 否则排到最前面解码（之前排队的「当前图」作废）。不整理缓存（前后几张还没更新）；之后要调用 `preload`
    pub fn request(&mut self, path: &Path) -> Option<Loaded> {
        if self.current.as_deref() != Some(path) {
            self.pinned = None;
            // 命中缓存时也要撤下排队的上一张。仍需要的邻图由 preload 按新顺序接管。
            self.shared.queue.lock().expect("lock").jobs.retain(|j| j.kind != Kind::Current);
        }
        self.current = Some(path.to_path_buf());
        self.drain();
        if let Some(full) = self.cache.get(path).and_then(|e| e.full.clone()) {
            return Some(full);
        }
        if self.fresh_preview(path).is_none() {
            self.decode_now(path);
        }
        None
    }

    /// 当前图要原图像素（放大到缩略图不够清楚、编辑、复制、另存为）：留住，没有就马上解码
    pub fn want_full(&mut self, path: &Path) -> Option<Loaded> {
        self.current = Some(path.to_path_buf());
        self.pinned = Some(path.to_path_buf());
        self.drain();
        if let Some(full) = self.cache.get(path).and_then(|e| e.full.clone()) {
            return Some(full);
        }
        self.decode_now(path);
        None
    }

    /// 当前图不再要原图：有按当前窗口做的缩略图时下次整理缓存就放掉
    pub fn release_full(&mut self, path: &Path) {
        if self.pinned.as_deref() == Some(path) {
            self.pinned = None;
        }
        self.dirty = true;
    }

    fn decode_now(&mut self, path: &Path) {
        let mut q = self.shared.queue.lock().expect("lock");
        q.jobs.retain(|j| j.kind != Kind::Current && !(j.path == path && j.kind == Kind::Preload));
        let full = self.pinned.as_deref() == Some(path);
        if let Some(job) = q.decoding(path) {
            if full {
                job.want_full.store(true, Ordering::Relaxed);
            }
            return;
        }
        let job = Job::new(path.to_path_buf(), Kind::Current, None);
        job.want_full.store(full, Ordering::Relaxed);
        q.jobs.push_front(job);
        self.shared.cv.notify_all();
    }

    /// 缩略图（可能是按之前的窗口大小做的）
    pub fn preview(&self, path: &Path) -> Option<Arc<Preview>> {
        self.cache.get(path)?.preview.clone()
    }

    /// 适应窗口后以完整纹理替代同一份解码结果。只有符合默认打开比例的预览才供后续切图复用。
    pub(crate) fn reuse_preview(&mut self, path: &Path, decoded: &Arc<Decoded>, zoom: f32, tex: egui::TextureHandle) -> Option<Arc<Preview>> {
        let target = self.target?;
        let entry = self.cache.get_mut(path)?;
        let same_source = match &entry.full {
            Some(Ok(full)) => Arc::ptr_eq(full, decoded),
            Some(Err(_)) => false,
            None => entry.preview_source.ptr_eq(&Arc::downgrade(decoded)),
        };
        if !same_source {
            return None;
        }
        let info = &decoded.info;
        let default_zoom = View::fit_zoom(target.fit, target.canvas, target.ppp, egui::vec2(info.width as f32, info.height as f32));
        let (w, h) = exact_size(info.width, info.height, zoom);
        if zoom >= 0.999 || !exact_fits(w, h, target.max_side) || tex.size() != [w as usize, h as usize] {
            return None;
        }
        let preview = Arc::new(Preview { info: info.clone(), zoom, size: [w, h], tex });
        if zoom == default_zoom {
            entry.preview = Some(preview.clone());
            entry.preview_source = Arc::downgrade(decoded);
            entry.evaluated = Some(target);
        }
        entry.full = None;
        Some(preview)
    }

    /// 按当前窗口大小做的缩略图
    pub fn fresh_preview(&self, path: &Path) -> Option<Arc<Preview>> {
        let e = self.cache.get(path)?;
        if e.evaluated != self.target || self.target.is_none() {
            return None;
        }
        e.preview.clone()
    }

    pub(crate) fn can_preview(&self, path: &Path) -> bool {
        self.cache.get(path).is_some_and(|e| e.can_preview)
    }

    pub fn get(&self, path: &Path) -> Option<Loaded> {
        self.cache.get(path)?.full.clone()
    }

    /// 当前图的前后几张（按优先顺序）：不在里面的丢掉，缺的排队预读（替换掉之前排队的预读）
    pub fn preload(&mut self, paths: &[PathBuf]) {
        self.neighbors = paths.iter().filter(|p| self.current.as_ref() != Some(*p)).cloned().collect();
        self.drain();
        self.trim();
        let target = self.target;
        let missing: Vec<&PathBuf> = self.neighbors.iter().filter(|p| !self.cache.get(*p).is_some_and(|e| e.ready_for(target))).collect();
        let mut q = self.shared.queue.lock().expect("lock");
        let keep = |p: &PathBuf| self.current.as_ref() == Some(p) || self.neighbors.contains(p);
        q.cancel(|j| !keep(&j.path));
        q.jobs.retain(|j| j.kind != Kind::Preload);
        for p in missing {
            if q.decoding(p).is_none() {
                q.jobs.push_back(Job::new(p.clone(), Kind::Preload, None));
            }
        }
        self.update_preload_budget(&mut q);
        self.shared.cv.notify_all();
    }

    fn update_preload_budget(&self, q: &mut Queue) {
        if !self.target.is_some_and(|t| t.fit == FitMode::Actual) {
            return;
        }
        let current = self.current.as_ref().and_then(|p| self.cache.get(p));
        let mut room = self.budget.saturating_sub(current.map_or(0, Entry::bytes));
        for path in &self.neighbors {
            if let Some(job) = q.jobs.iter_mut().find(|j| j.kind == Kind::Preload && &j.path == path) {
                job.original_budget = Some(room);
            }
            if let Some(entry) = self.cache.get(path) {
                room = room.saturating_sub(entry.bytes());
            }
        }
    }

    /// 只留当前图和前后几张；有了按当前窗口做的缩略图就放掉原图（当前图要原图时除外）；超出上限时先丢最远的
    fn trim(&mut self) {
        self.dirty = false;
        let current = self.current.clone();
        let neighbors = &self.neighbors;
        self.cache.retain(|p, _| current.as_ref() == Some(p) || neighbors.contains(p));
        let mut shrink = Vec::new();
        let unpinned = current.iter().filter(|c| self.pinned.as_ref() != Some(*c));
        for p in unpinned.chain(&self.neighbors) {
            let Some(e) = self.cache.get_mut(p) else { continue };
            let Some(Ok(d)) = &e.full else { continue };
            match (e.evaluated == self.target, &e.preview) {
                // 缩略图做好了：原图放掉
                (true, Some(_)) => {
                    e.preview_source = Arc::downgrade(d);
                    e.full = None;
                }
                // 不适用（太小、原始大小、动图）：留着原图
                (true, None) => {}
                // 还没按这个窗口做过：先在后台缩小，做好前原图还在，切回来照样马上显示
                (false, _) if self.target.is_some() => shrink.push((p.clone(), d.clone())),
                (false, _) => {}
            }
        }
        let mut total: usize = self.cache.values().map(Entry::bytes).sum();
        let mut evicted = Vec::new();
        for p in self.neighbors.iter().rev() {
            if total <= self.budget {
                break;
            }
            if let Some(e) = self.cache.remove(p) {
                total -= e.bytes();
                evicted.push(p.clone());
            }
        }
        if shrink.is_empty() && evicted.is_empty() && !self.target.is_some_and(|t| t.fit == FitMode::Actual) {
            return;
        }
        let mut q = self.shared.queue.lock().expect("lock");
        self.update_preload_budget(&mut q);
        q.cancel(|j| j.kind != Kind::Current && evicted.contains(&j.path));
        for (path, d) in shrink {
            let queued = q.jobs.iter().any(|j| j.kind == Kind::Shrink && j.path == path) || q.busy.iter().any(|b| b.active() && b.kind == Kind::Shrink && b.path == path);
            if !evicted.contains(&path) && !queued {
                q.jobs.push_back(Job::new(path, Kind::Shrink, Some(d)));
                self.wake_pending = true;
            }
        }
    }

    /// 不再看文件夹里的图（粘贴的图、文件夹空了）：全部放掉
    pub fn release(&mut self) {
        self.current = None;
        self.pinned = None;
        self.neighbors.clear();
        self.cache.clear();
        self.shared.queue.lock().expect("lock").cancel(|_| true);
    }

    pub(crate) fn file_stamp(&self, path: &Path) -> Option<FileStamp> {
        self.cache.get(path)?.stamp
    }

    /// 缓存跟随文件改名。旧路径的任务作废，尚缺的原图按新路径重新请求。
    pub(crate) fn renamed(&mut self, from: &Path, to: &Path) {
        self.drain();
        let pinned = self.pinned.as_deref() == Some(from);
        let entry = self.cache.remove(from);
        self.forget(from);
        self.forget(to);
        self.neighbors.retain(|p| p != to);
        if let Some(entry) = entry {
            self.cache.insert(to.to_path_buf(), entry);
            self.dirty = true;
        }
        if pinned {
            self.want_full(to);
        } else {
            self.request(to);
        }
    }

    /// 放进已解码好的保存结果，它就是当前图
    pub fn insert(&mut self, path: &Path, result: Loaded) {
        self.insert_saved(path, result, None);
    }

    pub(crate) fn insert_saved(&mut self, path: &Path, result: Loaded, stamp: Option<FileStamp>) {
        self.forget(path);
        self.current = Some(path.to_path_buf());
        self.pinned = None;
        self.neighbors.retain(|p| p != path);
        self.cache.insert(path.to_path_buf(), Entry { full: Some(result), stamp, ..Default::default() });
        self.dirty = true;
    }

    /// 文件变了或被删了：丢掉缓存，之前开始的解码作废
    pub fn forget(&mut self, path: &Path) {
        if self.pinned.as_deref() == Some(path) {
            self.pinned = None;
        }
        self.cache.remove(path);
        self.shared.queue.lock().expect("lock").cancel(|job| job.path == path);
    }

    /// 取回解码完成的结果并整理缓存；返回收到新图或错误的路径。
    /// 不叫醒解码线程：界面先按新的缓存换掉画面（换回缩略图时放掉原图），然后调用 `wake`
    pub fn poll(&mut self) -> Vec<PathBuf> {
        let done = self.drain();
        if self.dirty {
            self.trim();
        }
        done
    }

    /// 收到过结果就叫醒解码线程（排着的缩小、预读可以开始了）
    pub fn wake(&mut self) {
        if std::mem::take(&mut self.wake_pending) {
            self.shared.cv.notify_all();
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        let mut queue = self.shared.queue.lock().expect("lock");
        queue.stopped = true;
        queue.cancel(|_| true);
        self.shared.cv.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still(w: u32, h: u32, red: u8) -> Loaded {
        Ok(Arc::new(decode::from_rgba(image::RgbaImage::from_pixel(w, h, image::Rgba([red, 0, 0, 255])), "PNG")))
    }

    fn target() -> Target {
        Target { fit: FitMode::Fit, canvas: egui::vec2(100.0, 100.0), ppp: 1.0, max_side: 8192 }
    }

    /// 没有解码线程：测试自己取任务、交结果
    fn manual() -> (Loader, Sender<Done>) {
        let mut l = Loader::new(0, Options::default(), 1 << 30);
        let (tx, rx) = channel();
        l.rx = rx;
        (l, tx)
    }

    fn take(l: &Loader) -> Option<Arc<Job>> {
        l.shared.queue.lock().unwrap().take()
    }

    /// 像解码线程一样做完一个任务（解码结果由测试给出）；有 target 时也做缩略图
    fn finish(tx: &Sender<Done>, job: &Arc<Job>, full: Loaded, target: Option<Target>) {
        let ctx = egui::Context::default();
        let mut output = Output { full: job.decoded.is_none().then_some(full), ..Default::default() };
        output.shrink(job, target, Some(&ctx));
        tx.send(Done { job: job.clone(), output }).unwrap();
    }

    fn red(l: &Loader, p: &Path) -> Option<u8> {
        Some(l.get(p)?.ok()?.first_image().get_pixel(0, 0)[0])
    }

    #[test]
    fn dropping_loader_releases_idle_workers() {
        let loader = Loader::new(2, Options::default(), 1 << 20);
        let shared = Arc::downgrade(&loader.shared);
        drop(loader);
        let start = Instant::now();
        while shared.strong_count() != 0 {
            assert!(start.elapsed().as_secs() < 5, "idle workers leaked");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn old_decode_cannot_replace_newly_saved_or_reloaded_pixels() {
        let (mut loader, tx) = manual();
        let path = PathBuf::from("image.png");
        assert!(loader.request(&path).is_none());
        let old = take(&loader).unwrap();
        loader.insert(&path, still(2, 1, 200));
        finish(&tx, &old, still(2, 1, 10), None);
        assert!(loader.poll().is_empty());
        assert_eq!(red(&loader, &path), Some(200));
        loader.forget(&path);
        assert!(loader.request(&path).is_none());
        let new = take(&loader).unwrap();
        finish(&tx, &old, still(2, 1, 10), None);
        finish(&tx, &new, still(2, 1, 150), None);
        assert_eq!(loader.poll(), vec![path.clone()]);
        assert_eq!(red(&loader, &path), Some(150));
    }

    #[test]
    fn rename_keeps_preview_and_restarts_only_a_pending_original() {
        let (mut loader, tx) = manual();
        let (a, b, c) = (Path::new("a.jpg"), Path::new("b.jpg"), Path::new("c.jpg"));
        loader.set_target(target());
        loader.request(a);
        let first = take(&loader).unwrap();
        finish(&tx, &first, still(800, 600, 1), Some(target()));
        loader.poll();
        let preview = loader.fresh_preview(a).unwrap();
        loader.renamed(a, b);
        assert!(loader.preview(a).is_none());
        assert!(Arc::ptr_eq(&preview, &loader.fresh_preview(b).unwrap()));
        assert!(take(&loader).is_none());

        loader.want_full(b);
        let obsolete = take(&loader).unwrap();
        loader.renamed(b, c);
        assert!(!obsolete.active());
        let new = take(&loader).unwrap();
        assert_eq!(new.path, c);
        finish(&tx, &obsolete, still(800, 600, 2), Some(target()));
        finish(&tx, &new, still(800, 600, 3), Some(target()));
        loader.poll();
        assert_eq!(red(&loader, c), Some(3));
        loader.renamed(c, a);
        loader.poll();
        assert_eq!(red(&loader, a), Some(3));
        assert!(take(&loader).is_none());
    }

    #[test]
    fn oversized_preview_follows_content_through_rename_and_replacement() {
        let path = std::env::temp_dir().join(format!("liteview-header-{}.bmp", std::process::id()));
        let opts = Options { max_alloc: 1024, ..Default::default() };
        let (mut loader, tx) = manual();
        for format in [image::ImageFormat::Png, image::ImageFormat::Bmp] {
            image::RgbImage::new(64, 64).save_with_format(&path, format).unwrap();
            loader.forget(&path);
            assert!(loader.request(&path).is_none());
            let job = take(&loader).unwrap();
            let output = work(&job, None, None, &opts);
            tx.send(Done { job, output }).unwrap();
            loader.poll();
            assert!(matches!(loader.get(&path), Some(Err(Error::TooLarge { .. }))));
            assert_eq!(loader.can_preview(&path), format == image::ImageFormat::Png);
            if format == image::ImageFormat::Png {
                let new = path.with_extension("png");
                loader.renamed(&path, &new);
                assert!(loader.can_preview(&new));
                assert!(!loader.can_preview(&path));
                loader.renamed(&new, &path);
            }
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn decodes_in_background_and_caches() {
        let dir = std::env::temp_dir().join(format!("liteview-loader-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.png");
        image::RgbaImage::from_pixel(8, 4, image::Rgba([1, 2, 3, 255])).save(&p).unwrap();
        let mut l = Loader::new(1, Options::default(), 1 << 30);
        assert!(l.request(&p).is_none());
        let t = Instant::now();
        while l.poll().is_empty() {
            assert!(t.elapsed().as_secs() < 10, "timeout");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let d = l.request(&p).unwrap().unwrap();
        assert_eq!((d.info.width, d.info.height), (8, 4));
        assert!(l.request(&dir.join("missing.png")).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finished_but_unread_result_is_not_decoded_again() {
        let (mut l, tx) = manual();
        let p = PathBuf::from("a.png");
        assert!(l.request(&p).is_none());
        let job = take(&l).unwrap();
        // 已解完、还没被取走时再要同一张：先收结果，不重复排队
        finish(&tx, &job, still(4, 4, 7), None);
        assert!(l.request(&p).is_some_and(|r| r.is_ok()));
        assert!(take(&l).is_none());
        // 预读已经在解的图成了当前图：等它，不另起一次
        l.preload(&[PathBuf::from("b.png")]);
        let pre = take(&l).unwrap();
        assert_eq!(pre.kind, Kind::Preload);
        assert!(l.request(Path::new("b.png")).is_none());
        assert!(take(&l).is_none());
        finish(&tx, &pre, still(4, 4, 9), None);
        assert!(l.request(Path::new("b.png")).is_some());
    }

    #[test]
    fn original_pixels_are_kept_only_while_needed() {
        let (mut l, tx) = manual();
        l.set_target(target());
        let (a, b, c) = (PathBuf::from("a.png"), PathBuf::from("b.png"), PathBuf::from("c.png"));
        l.request(&a);
        l.preload(std::slice::from_ref(&b));
        let job = take(&l).unwrap();
        assert_eq!(job.kind, Kind::Current);
        // 当前图解完之前不预读
        assert!(take(&l).is_none());
        finish(&tx, &job, still(800, 600, 1), Some(target()));
        l.poll();
        // 按窗口大小看：当前图也只留缩略图（800×600 在 100×100 的窗口里是 12.5%）
        assert!(l.cache[&a].full.is_none());
        assert_eq!(l.fresh_preview(&a).map(|p| (p.zoom, p.size)), Some((0.125, [100, 75])));
        let pre = take(&l).unwrap();
        assert_eq!((pre.kind, pre.path.as_path()), (Kind::Preload, b.as_path()));
        finish(&tx, &pre, still(800, 600, 2), Some(target()));
        l.poll();
        assert!(l.cache[&b].full.is_none() && l.cache[&b].preview.is_some());
        // 放大（要原图）：重新解码并留住
        assert!(l.want_full(&a).is_none());
        let job = take(&l).unwrap();
        assert_eq!((job.kind, job.path.as_path()), (Kind::Current, a.as_path()));
        finish(&tx, &job, still(800, 600, 1), Some(target()));
        l.poll();
        assert!(l.cache[&a].full.is_some());
        // 不再需要：放掉
        l.release_full(&a);
        l.poll();
        assert!(l.cache[&a].full.is_none());
        // 切到 b：有按当前窗口做的缩略图，不用解码；接着预读 c
        assert!(l.request(&b).is_none());
        l.preload(&[c.clone(), a.clone()]);
        let next = take(&l).unwrap();
        assert_eq!((next.kind, next.path.as_path()), (Kind::Preload, c.as_path()));
        // 跳到很远：之前的都不留
        l.request(Path::new("z.png"));
        l.preload(&[]);
        assert!(l.cache.is_empty());
    }

    #[test]
    fn cached_navigation_discards_queued_and_in_flight_work_outside_the_new_range() {
        let (mut loader, tx) = manual();
        let (a, b, c) = (PathBuf::from("a.png"), PathBuf::from("b.png"), PathBuf::from("c.png"));
        loader.insert(&a, still(3, 3, 1));
        loader.request(&b);
        let old = take(&loader).unwrap();
        loader.request(&c);
        assert!(loader.request(&a).is_some());
        loader.preload(&[]);
        assert!(take(&loader).is_none());
        assert!(!old.active());
        // 回到同一文件，过期结果不会占用新请求的位置或覆盖新像素。
        loader.request(&b);
        let new = take(&loader).unwrap();
        finish(&tx, &old, still(3, 3, 10), None);
        assert!(loader.poll().is_empty());
        assert!(loader.request(&b).is_none());
        assert!(take(&loader).is_none());
        finish(&tx, &new, still(3, 3, 20), None);
        assert_eq!(loader.poll(), std::slice::from_ref(&b));
        assert_eq!(red(&loader, &b), Some(20));
    }

    #[test]
    fn neighbors_in_range_continue_but_release_discards_unread_results() {
        let (mut loader, tx) = manual();
        let (a, b) = (PathBuf::from("a.png"), PathBuf::from("b.png"));
        loader.request(&a);
        let job = take(&loader).unwrap();
        loader.request(&b);
        loader.preload(std::slice::from_ref(&a));
        assert!(job.active());
        finish(&tx, &job, still(4, 2, 1), None);
        loader.release();
        assert!(!job.active());
        assert!(loader.poll().is_empty());
        assert!(loader.background_idle());
    }

    #[test]
    fn skipped_preload_retries_as_current_even_if_navigation_raced_the_result() {
        let (mut loader, tx) = manual();
        let actual = Target { fit: FitMode::Actual, ..target() };
        loader.set_target(actual);
        let (a, b) = (PathBuf::from("a.jpg"), PathBuf::from("b.jpg"));
        loader.set_budget(1024);
        loader.request(&a);
        loader.preload(std::slice::from_ref(&b));
        let current = take(&loader).unwrap();
        finish(&tx, &current, still(32, 32, 1), Some(actual));
        loader.poll();
        let job = take(&loader).unwrap();
        assert_eq!(job.original_budget, Some(0));
        let output = work(&job, Some(actual), None, &Options::default());
        assert!(output.full.is_none());
        loader.request(&b);
        loader.preload(std::slice::from_ref(&a));
        assert!(take(&loader).is_none());
        tx.send(Done { job, output }).unwrap();
        assert!(loader.poll().is_empty());
        let retry = take(&loader).unwrap();
        assert_eq!(retry.kind, Kind::Current);
        assert_eq!(retry.original_budget, None);
        finish(&tx, &retry, still(32, 32, 2), Some(actual));
        loader.poll();
        assert_eq!(red(&loader, &b), Some(2));
    }

    #[test]
    fn switching_to_actual_updates_already_queued_preloads() {
        let (mut loader, _) = manual();
        loader.set_target(target());
        loader.set_budget(1024);
        let current = Path::new("a.jpg");
        loader.insert(current, still(32, 32, 1));
        assert!(loader.want_full(current).is_some());
        loader.preload(&["b.jpg".into()]);
        loader.set_target(Target { fit: FitMode::Actual, ..target() });
        let job = take(&loader).unwrap();
        assert_eq!(job.kind, Kind::Preload);
        assert_eq!(job.original_budget, Some(0));
    }

    #[test]
    fn over_budget_drops_the_farthest_neighbor_first() {
        let (mut l, tx) = manual();
        // 「原始大小」：不做缩略图，邻居留原图
        let actual = Target { fit: FitMode::Actual, ..target() };
        l.set_target(actual);
        l.set_budget(still(64, 64, 0).unwrap().bytes() * 2);
        let (cur, next, prev) = (PathBuf::from("b.png"), PathBuf::from("c.png"), PathBuf::from("a.png"));
        l.request(&cur);
        l.preload(&[next.clone(), prev.clone()]);
        for room in [None, Some(64 * 64 * 4), Some(0)] {
            let job = take(&l).unwrap();
            assert_eq!(job.original_budget, room);
            finish(&tx, &job, still(64, 64, 0), Some(actual));
            l.poll();
        }
        assert!(l.cache.contains_key(&cur) && l.cache.contains_key(&next));
        assert!(!l.cache.contains_key(&prev));
    }

    #[test]
    fn current_image_first_and_one_background_job_at_a_time() {
        let mut q = Queue::default();
        let job = |p: &str, kind| Job::new(p.into(), kind, None);
        q.jobs.extend([job("p1", Kind::Preload), job("p2", Kind::Preload), job("s", Kind::Shrink), job("c", Kind::Current)]);
        let path = |j: Option<Arc<Job>>| j.map(|j| j.path.clone());
        assert_eq!(path(q.take()), Some("c".into()));
        // 当前图在解：缩小可以同时做，预读要等
        assert_eq!(path(q.take()), Some("s".into()));
        assert!(q.take().is_none());
        q.busy.clear();
        assert_eq!(path(q.take()), Some("p1".into()));
        assert!(q.take().is_none());
        // 预读在解时，新的当前图不用等
        q.jobs.push_front(job("c2", Kind::Current));
        assert_eq!(path(q.take()), Some("c2".into()));
    }

    #[test]
    fn saved_pixels_schedule_a_preview_without_another_decode_or_navigation() {
        let (mut l, tx) = manual();
        l.set_target(target());
        let path = Path::new("saved.png");
        l.preload(&[path.to_path_buf()]);
        let saved = still(800, 600, 7).unwrap();
        l.insert(path, Ok(saved.clone()));
        l.poll();
        assert!(l.wake_pending);
        assert!(l.neighbors.is_empty());
        let job = take(&l).unwrap();
        assert_eq!(job.kind, Kind::Shrink);
        finish(&tx, &job, Err(Error::NotFound), Some(target()));
        l.poll();
        assert!(l.get(path).is_none());
        assert_eq!(l.fresh_preview(path).unwrap().size, [100, 75]);
        assert!(take(&l).is_none());

        // 编辑中窗口改大，退出时界面才知道新的尺寸。缓存已放掉原图，界面还持有它。
        let larger = Target { canvas: egui::vec2(200.0, 200.0), ..target() };
        l.set_target(larger);
        let new = make_preview(&saved, &larger, &egui::Context::default()).unwrap();
        let other = still(800, 600, 8).unwrap();
        assert!(l.reuse_preview(path, &other, new.zoom, new.tex.clone()).is_none());
        assert!(l.reuse_preview(path, &saved, new.zoom, new.tex.clone()).is_some());
        assert_eq!(l.fresh_preview(path).unwrap().size, [200, 150]);
        l.insert(path, Ok(other));
        assert!(l.reuse_preview(path, &saved, new.zoom, new.tex).is_none());
    }

    #[test]
    fn resized_preview_reuses_only_the_matching_texture_and_file_revision() {
        let (mut l, _) = manual();
        let ctx = egui::Context::default();
        let path = Path::new("resized.png");
        let original = still(800, 600, 5).unwrap();
        l.insert(path, Ok(original.clone()));
        l.want_full(path);
        l.set_target(target());
        let old = make_preview(&original, &target(), &ctx).unwrap();
        let larger = Target { canvas: egui::vec2(200.0, 200.0), ..target() };
        l.set_target(larger);
        let new = make_preview(&original, &larger, &ctx).unwrap();
        let replaced = still(800, 600, 7).unwrap();
        assert!(l.reuse_preview(path, &original, new.zoom, old.tex).is_none());
        assert!(l.reuse_preview(path, &replaced, new.zoom, new.tex.clone()).is_none());
        assert!(l.fresh_preview(path).is_none());
        let preview = l.reuse_preview(path, &original, new.zoom, new.tex.clone()).unwrap();
        assert_eq!(preview.tex.id(), new.tex.id());
        l.release_full(path);
        l.poll();
        assert!(l.get(path).is_none());
        assert_eq!(l.fresh_preview(path).unwrap().size, [200, 150]);
        assert!(l.want_full(path).is_none());
        assert_eq!(take(&l).unwrap().kind, Kind::Current);
    }

    #[test]
    fn manual_fit_releases_pixels_without_replacing_the_default_preview() {
        let ctx = egui::Context::default();
        let path = Path::new("manual-fit.png");
        for fit in [FitMode::Actual, FitMode::FitWidth] {
            let (mut l, tx) = manual();
            let default = Target { fit, ..target() };
            l.set_target(default);
            l.want_full(path);
            let original = still(600, 800, 5).unwrap();
            finish(&tx, &take(&l).unwrap(), Ok(original.clone()), Some(default));
            l.poll();
            let before = l.fresh_preview(path).map(|p| p.tex.id());
            assert_eq!(before.is_some(), fit == FitMode::FitWidth);
            let fitted = make_preview(&original, &target(), &ctx).unwrap();
            let p = l.reuse_preview(path, &original, fitted.zoom, fitted.tex).unwrap();
            assert_eq!(p.size, [75, 100]);
            l.release_full(path);
            l.poll();
            assert!(l.get(path).is_none());
            assert_eq!(l.fresh_preview(path).map(|p| p.tex.id()), before);
            assert!(l.want_full(path).is_none());
            assert_eq!(take(&l).unwrap().kind, Kind::Current);
        }
    }

    #[test]
    fn preview_source_matches_full_levels_for_odd_edges_and_transparency() {
        let cancelled = AtomicBool::new(false);
        for alpha in [false, true] {
            let pixels = image::RgbaImage::from_fn(1025, 305, |x, y| {
                image::Rgba([x as u8, y as u8, (x + y) as u8, if alpha { (x * y) as u8 } else { 255 }])
            });
            let d = decode::from_rgba(pixels, "PNG");
            let Content::Still { image, levels } = d.content else { unreachable!() };
            let all: Vec<_> = std::iter::once(&image).chain(&levels).collect();
            let sizes: Vec<_> = all.iter().map(|l| l.dimensions()).collect();
            for (w, h) in [(520, 151), (513, 153), (513, 154), (257, 77), (1, 1)] {
                let src = decode::preview_source(image.clone(), alpha, w, h, &cancelled).unwrap();
                assert_eq!(&src, all[exact_source(&sizes, w, h)]);
            }
        }
    }

    #[test]
    fn preview_racing_zoom_or_resize_retries_with_current_requirements() {
        let path = std::env::temp_dir().join(format!("liteview-race-{}.png", std::process::id()));
        image::RgbImage::new(800, 600).save(&path).unwrap();
        let ctx = egui::Context::default();
        for full in [false, true] {
            let (mut loader, tx) = manual();
            loader.set_target(target());
            loader.request(&path);
            let job = take(&loader).unwrap();
            let output = work(&job, Some(target()), Some(&ctx), &Options::default());
            assert!(output.full.is_none() && output.preview.is_some());
            if full {
                loader.want_full(&path);
            } else {
                loader.set_target(Target { canvas: egui::vec2(200.0, 200.0), ..target() });
            }
            assert!(take(&loader).is_none());
            tx.send(Done { job, output }).unwrap();
            loader.poll();
            let job = take(&loader).unwrap();
            let output = work(&job, loader.target, Some(&ctx), &Options::default());
            tx.send(Done { job, output }).unwrap();
            loader.poll();
            assert_eq!(loader.get(&path).is_some(), full);
            assert_eq!(loader.fresh_preview(&path).unwrap().size, if full { [100, 75] } else { [200, 150] });
            assert!(loader.background_idle());
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn preview_is_the_fitted_exact_downscale() {
        let t = Target { fit: FitMode::Fit, canvas: egui::vec2(600.0, 450.0), ppp: 1.0, max_side: 8192 };
        let ctx = egui::Context::default();
        let big = still(1600, 1200, 3).unwrap();
        let p = make_preview(&big, &t, &ctx).expect("smaller than the window needs");
        let zoom = View::fit_zoom(FitMode::Fit, t.canvas, t.ppp, egui::vec2(1600.0, 1200.0));
        assert_eq!(p.zoom, zoom);
        let (w, h) = exact_size(1600, 1200, zoom);
        assert_eq!((p.size, p.tex.size()), ([w, h], [w as usize, h as usize]));
        // 打开时就按原图显示的：不做缩略图
        assert!(make_preview(&still(300, 200, 3).unwrap(), &t, &ctx).is_none());
        assert!(make_preview(&big, &Target { fit: FitMode::Actual, ..t }, &ctx).is_none());
        let frame = |red| decode::Frame { image: still(1600, 1200, red).unwrap().first_image().clone(), delay: std::time::Duration::from_millis(100) };
        let anim = Decoded {
            info: big.info.clone(),
            content: Content::Animation { frames: vec![frame(1), frame(2)], delays: vec![std::time::Duration::from_millis(100); 2], plays: None, source: None },
        };
        assert!(make_preview(&anim, &t, &ctx).is_none());
    }
}
