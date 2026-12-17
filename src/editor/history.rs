//! 文档与撤销历史。
//!
//! 一步改动记下改动前的像素：局部改动按 256×256 分块只存动过的块，裁剪、调整大小、旋转这类整张图的
//! 改动存整张图。撤销时把存的块与图上的块互换，换下来的就是重做用的数据，所以每块只存一份。
//! 总内存（默认 512 MB）或步数超出上限时丢弃最早的步骤。历史只在内存里，不写磁盘。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};

use image::RgbaImage;

use super::{IRect, TILE, tile_rect};

/// 改动前的分块（还没改的块不在里面）
#[derive(Default)]
pub struct Saved {
    pub tiles: HashMap<(u32, u32), Vec<u8>>,
}

impl Saved {
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// 要改 rect 之前调用：把还没存过的块存下来
    pub fn touch(&mut self, img: &RgbaImage, rect: IRect) {
        let (w, h) = img.dimensions();
        for t in rect.intersect(&IRect::full(w, h)).tiles() {
            self.tiles.entry(t).or_insert_with(|| read_tile(img, tile_rect(t.0, t.1, w, h)));
        }
    }

    pub fn bytes(&self) -> usize {
        self.tiles.values().map(Vec::len).sum()
    }

    /// 改动前的像素（还没存的块就是图上现在的）
    pub fn original(&self, img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
        let (w, h) = img.dimensions();
        match self.tiles.get(&(x / TILE, y / TILE)) {
            Some(data) => {
                let r = tile_rect(x / TILE, y / TILE, w, h);
                let i = (((y - r.y0) * r.width() + (x - r.x0)) * 4) as usize;
                [data[i], data[i + 1], data[i + 2], data[i + 3]]
            }
            None => img.get_pixel(x, y).0,
        }
    }

    /// 改动前 rect 这块区域的像素（按行连续）
    pub fn region(&self, img: &RgbaImage, rect: IRect) -> Vec<u8> {
        let (w, h) = img.dimensions();
        let rw = rect.width() as usize;
        let mut out = vec![0u8; rw * rect.height() as usize * 4];
        for t in rect.tiles() {
            let tr = tile_rect(t.0, t.1, w, h);
            let part = tr.intersect(&rect);
            let saved = self.tiles.get(&t);
            for y in part.y0..part.y1 {
                let dst = ((y - rect.y0) as usize * rw + (part.x0 - rect.x0) as usize) * 4;
                let n = part.width() as usize * 4;
                let src = match saved {
                    Some(d) => &d[(((y - tr.y0) * tr.width() + (part.x0 - tr.x0)) * 4) as usize..][..n],
                    None => &img.as_raw()[((y as usize * w as usize) + part.x0 as usize) * 4..][..n],
                };
                out[dst..dst + n].copy_from_slice(src);
            }
        }
        out
    }

    /// 存下来之后没有真的改动的块不留
    pub fn prune(&mut self, img: &RgbaImage) {
        let (w, h) = img.dimensions();
        self.tiles.retain(|t, data| !tile_matches(img, tile_rect(t.0, t.1, w, h), data));
    }

    /// 放弃改动：把存的块写回图上；返回涉及的范围
    pub fn restore(self, img: &mut RgbaImage) -> IRect {
        let (w, h) = img.dimensions();
        let mut dirty = IRect::EMPTY;
        for (t, data) in self.tiles {
            let r = tile_rect(t.0, t.1, w, h);
            write_tile(img, r, &data);
            dirty = dirty.union(&r);
        }
        dirty
    }
}

pub fn read_tile(img: &RgbaImage, r: IRect) -> Vec<u8> {
    let w = img.width() as usize;
    let mut out = Vec::with_capacity(r.area() as usize * 4);
    for y in r.y0..r.y1 {
        let s = (y as usize * w + r.x0 as usize) * 4;
        out.extend_from_slice(&img.as_raw()[s..s + r.width() as usize * 4]);
    }
    out
}

/// 按行比较，避免在结束笔画和文字命中测试时为每块再分配一份像素。
pub(crate) fn tile_matches(img: &RgbaImage, r: IRect, data: &[u8]) -> bool {
    let w = img.width() as usize;
    let n = r.width() as usize * 4;
    data.len() == n * r.height() as usize && (r.y0..r.y1).enumerate().all(|(row, y)| {
        let s = (y as usize * w + r.x0 as usize) * 4;
        img.as_raw()[s..s + n] == data[row * n..row * n + n]
    })
}

pub fn write_tile(img: &mut RgbaImage, r: IRect, data: &[u8]) {
    let w = img.width() as usize;
    let n = r.width() as usize * 4;
    let raw: &mut [u8] = img;
    for (row, y) in (r.y0..r.y1).enumerate() {
        let s = (y as usize * w + r.x0 as usize) * 4;
        raw[s..s + n].copy_from_slice(&data[row * n..row * n + n]);
    }
}

/// 把存的块与图上的块互换（撤销 / 重做）
fn swap_tiles(img: &mut RgbaImage, tiles: &mut HashMap<(u32, u32), Vec<u8>>) -> IRect {
    let (w, h) = img.dimensions();
    let mut dirty = IRect::EMPTY;
    for (t, data) in tiles.iter_mut() {
        let r = tile_rect(t.0, t.1, w, h);
        let n = r.width() as usize * 4;
        let raw: &mut [u8] = img;
        for (row, y) in (r.y0..r.y1).enumerate() {
            let s = (y as usize * w as usize + r.x0 as usize) * 4;
            raw[s..s + n].swap_with_slice(&mut data[row * n..row * n + n]);
        }
        dirty = dirty.union(&r);
    }
    dirty
}

enum Change {
    Tiles(HashMap<(u32, u32), Vec<u8>>),
    Whole(Arc<RgbaImage>),
    /// 共用选区原画布。预算紧张时可改存有变化的图块，不挤掉本来能保留的步骤。
    Selection { image: Arc<RgbaImage>, changed: Vec<(u32, u32)>, tile_bytes: usize },
}

struct Step {
    change: Change,
    /// 这一步打了码（撤销到它之前就不算打过码）
    redact: bool,
    /// 这一步之前 / 之后的版本号
    before: u64,
    after: u64,
}

impl Step {
    fn bytes(&self) -> usize {
        match &self.change {
            Change::Tiles(t) => t.values().map(Vec::len).sum(),
            Change::Whole(img) => img.len(),
            Change::Selection { tile_bytes, .. } => *tile_bytes,
        }
    }

    /// 查看器仍持有原图时，另存图块反而多占一份。独占画布且余量不够时才提取图块。
    fn fit_selection(&mut self, spare: &mut usize, viewer: &Weak<RgbaImage>) {
        let Change::Selection { image, changed, tile_bytes } = &self.change else { return };
        if viewer.as_ptr() == Arc::as_ptr(image) && Arc::strong_count(image) > 1 {
            return;
        }
        let extra = image.len() - tile_bytes;
        if extra <= *spare {
            *spare -= extra;
        } else {
            let (w, h) = image.dimensions();
            let tiles = changed.iter().map(|&(x, y)| {
                ((x, y), read_tile(image, tile_rect(x, y, w, h)))
            }).collect();
            self.change = Change::Tiles(tiles);
        }
    }
}

/// 正在编辑的图
pub struct Doc {
    pub image: Arc<RgbaImage>,
    /// 只有查看器长期持有的原图可以免计整张画布。浮动选区和后台任务也会临时持有像素。
    viewer: Weak<RgbaImage>,
    undo: VecDeque<Step>,
    redo: VecDeque<Step>,
    bytes: usize,
    max_steps: usize,
    max_bytes: usize,
    /// 当前版本号（每次改动换一个新号，撤销回到旧号）
    pub rev: u64,
    next_rev: u64,
    /// 最近一次保存时的版本号
    pub saved_rev: u64,
    /// 打过码、但那一步已经被丢弃（撤销不回去了）
    redact_base: bool,
    /// 自上次取走以来改过的范围（更新显示用）
    dirty: IRect,
    /// 尺寸变了（显示要整张重建）
    resized: bool,
}

impl Doc {
    pub fn new(image: impl Into<Arc<RgbaImage>>, max_steps: usize, max_bytes: usize) -> Self {
        let image = image.into();
        Self {
            viewer: Arc::downgrade(&image),
            image,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            bytes: 0,
            max_steps: max_steps.max(1),
            max_bytes,
            rev: 0,
            next_rev: 1,
            saved_rev: 0,
            redact_base: false,
            dirty: IRect::EMPTY,
            resized: false,
        }
    }

    pub fn width(&self) -> u32 {
        self.image.width()
    }

    pub fn height(&self) -> u32 {
        self.image.height()
    }

    pub fn full(&self) -> IRect {
        IRect::full(self.width(), self.height())
    }

    /// 改图（查看器或后台线程还拿着这张图时先复制一份）
    pub fn image_mut(&mut self) -> &mut RgbaImage {
        Arc::make_mut(&mut self.image)
    }

    pub fn set_limits(&mut self, max_steps: usize, max_bytes: usize) {
        self.max_steps = max_steps.max(1);
        self.max_bytes = max_bytes;
        self.prune(true);
    }

    pub fn mark(&mut self, r: IRect) {
        self.dirty = self.dirty.union(&r.intersect(&self.full()));
    }

    /// 取走改过的范围；第二个值 = 尺寸变了
    pub fn take_dirty(&mut self) -> (IRect, bool) {
        (std::mem::take(&mut self.dirty), std::mem::take(&mut self.resized))
    }

    /// 局部改动做完：saved 是改之前存下的块（没真的改动的块会被去掉）；没有改动时不记一步
    pub fn commit(&mut self, mut saved: Saved, redact: bool) -> bool {
        saved.prune(&self.image);
        if saved.is_empty() {
            return false;
        }
        self.push(Change::Tiles(saved.tiles), redact);
        true
    }

    /// 选区移动或删除后，直接用拿起时的原画布作为撤销步骤。
    pub(crate) fn commit_canvas(&mut self, original: Arc<RgbaImage>) {
        debug_assert_eq!(self.image.dimensions(), original.dimensions());
        let (w, h) = original.dimensions();
        let changed: Vec<_> = self.full().tiles().filter(|&(tx, ty)| {
            let r = tile_rect(tx, ty, w, h);
            (r.y0..r.y1).any(|y| {
                let start = (y as usize * w as usize + r.x0 as usize) * 4;
                let end = start + r.width() as usize * 4;
                original.as_raw()[start..end] != self.image.as_raw()[start..end]
            })
        }).collect();
        if changed.is_empty() {
            self.image = original;
        } else if changed.len() == self.full().tiles().count() {
            self.push(Change::Whole(original), false);
        } else {
            let tile_bytes = changed.iter().map(|&(x, y)| tile_rect(x, y, w, h).area() as usize * 4).sum();
            self.push(Change::Selection { image: original, changed, tile_bytes }, false);
        }
    }

    /// 整张图换成新的（裁剪、调整大小、旋转翻转）
    pub fn replace(&mut self, image: RgbaImage) {
        let resized = image.dimensions() != self.image.dimensions();
        let old = std::mem::replace(&mut self.image, Arc::new(image));
        self.push(Change::Whole(old), false);
        self.resized |= resized;
        self.dirty = self.full();
    }

    fn push(&mut self, change: Change, redact: bool) {
        let step = Step { change, redact, before: self.rev, after: self.next_rev };
        self.rev = self.next_rev;
        self.next_rev += 1;
        self.bytes += step.bytes();
        self.undo.push_back(step);
        for s in self.redo.drain(..) {
            self.bytes -= s.bytes();
        }
        self.prune(true);
    }

    /// 优先保留离当前版本近的步骤。至少保留刚做的一步，单步可以超过内存上限。
    fn prune(&mut self, prefer_undo: bool) {
        while self.undo.len() + self.redo.len() > 1 && (self.undo.len() + self.redo.len() > self.max_steps || self.bytes > self.max_bytes) {
            let step = if self.undo.len() > self.redo.len() || (self.undo.len() == self.redo.len() && !prefer_undo) {
                let step = self.undo.pop_front().expect("undo step");
                self.redact_base |= step.redact;
                step
            } else {
                self.redo.pop_front().expect("redo step")
            };
            self.bytes -= step.bytes();
        }
        self.fit_selections();
    }

    /// 保存或外部重载换下原图时，旧缓存中的引用也只算临时持有。
    pub(crate) fn viewer_replaced(&mut self) {
        self.viewer = Weak::new();
        self.fit_selections();
    }

    fn fit_selections(&mut self) {
        let mut spare = self.max_bytes.saturating_sub(self.bytes);
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.fit_selection(&mut spare, &self.viewer);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(mut s) = self.undo.pop_back() else { return false };
        self.apply(&mut s.change);
        self.rev = s.before;
        self.redo.push_back(s);
        self.prune(false);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(mut s) = self.redo.pop_back() else { return false };
        self.apply(&mut s.change);
        self.rev = s.after;
        self.undo.push_back(s);
        self.prune(true);
        true
    }

    fn apply(&mut self, change: &mut Change) {
        match change {
            Change::Tiles(tiles) => {
                let d = swap_tiles(Arc::make_mut(&mut self.image), tiles);
                self.mark(d);
            }
            Change::Whole(img) | Change::Selection { image: img, .. } => {
                let resized = img.dimensions() != self.image.dimensions();
                // 裁剪、调整大小等步骤交换后，历史持有的是另一张不同大小的图。
                if resized {
                    self.bytes = self.bytes - img.len() + self.image.len();
                }
                std::mem::swap(&mut self.image, img);
                self.resized |= resized;
                self.dirty = self.full();
            }
        }
    }

    /// 有没保存的修改
    pub fn modified(&self) -> bool {
        self.rev != self.saved_rev
    }

    pub fn mark_saved(&mut self, rev: u64) {
        self.saved_rev = rev;
    }

    /// 当前的图打过码（保存时默认去掉元数据）
    pub fn redacted(&self) -> bool {
        self.redact_base || self.undo.iter().any(|s| s.redact)
    }

    /// 按改动图块和整图步骤计入撤销预算的字节数。
    pub fn history_bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 7 + y * 13) as u8, (x * 3) as u8, (y * 5) as u8, 255]))
    }

    fn paint(doc: &mut Doc, r: IRect, v: u8) {
        let mut saved = Saved::default();
        saved.touch(&doc.image, r);
        let img = doc.image_mut();
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                img.put_pixel(x, y, image::Rgba([v, v, v, 255]));
            }
        }
        doc.commit(saved, v == 0);
    }

    #[test]
    fn undo_to_the_start_restores_every_pixel() {
        let orig = noise(600, 300);
        let mut doc = Doc::new(orig.clone(), 100, 1 << 30);
        paint(&mut doc, IRect::new(10, 10, 300, 200), 9);
        paint(&mut doc, IRect::new(250, 0, 600, 50), 0);
        doc.replace(image::imageops::crop_imm(&*doc.image, 5, 5, 100, 80).to_image());
        paint(&mut doc, IRect::new(0, 0, 40, 40), 200);
        doc.replace(image::imageops::rotate90(&*doc.image));
        assert_eq!(doc.image.dimensions(), (80, 100));
        assert!(doc.redacted());
        let after = (*doc.image).clone();
        while doc.undo() {}
        assert_eq!(*doc.image, orig);
        assert!(!doc.modified() && !doc.redacted());
        while doc.redo() {}
        assert_eq!(*doc.image, after);
        assert!(doc.modified());
    }

    #[test]
    fn modified_follows_saved_revision() {
        let mut doc = Doc::new(noise(64, 64), 100, 1 << 30);
        paint(&mut doc, IRect::new(0, 0, 8, 8), 1);
        doc.mark_saved(doc.rev);
        assert!(!doc.modified());
        doc.undo();
        assert!(doc.modified());
        doc.redo();
        assert!(!doc.modified());
        // 改了又改回去不算一步
        let mut saved = Saved::default();
        saved.touch(&doc.image, IRect::new(0, 0, 4, 4));
        assert!(!doc.commit(saved, false));
    }

    #[test]
    fn selection_keeps_both_steps_on_undo_and_redo() {
        let original = Arc::new(noise(1024, 256));
        let tile = TILE as usize * TILE as usize * 4;
        for limit in [3 * tile, 4 * tile, 5 * tile] {
            let mut doc = Doc::new(original.clone(), 10, limit);
            let left = IRect::new(0, 0, 512, 256);
            crate::editor::ops::fill_rect(doc.image_mut(), left, [0; 4]);
            doc.commit_canvas(original.clone());
            assert_eq!(doc.history_bytes(), 2 * tile);
            assert!(matches!(&doc.undo[0].change, Change::Selection { image, .. } if Arc::ptr_eq(image, &original)));
            paint(&mut doc, IRect::new(900, 0, 901, 1), 0);
            let final_image = doc.image.clone();
            assert!(doc.undo() && doc.undo());
            assert_eq!(doc.image, original);
            doc.set_limits(10, 3 * tile);
            assert_eq!(doc.history_bytes(), 3 * tile);
            assert!(doc.redo() && doc.redo());
            assert_eq!(doc.image, final_image);
            assert!(doc.redacted());
        }
    }

    #[test]
    fn exclusive_selection_compacts_after_saving_and_counts_edge_tiles() {
        let original = Arc::new(noise(513, 260));
        let expected = (*original).clone();
        let bytes = 257 * 260 * 4;
        let mut doc = Doc::new(original.clone(), 10, bytes);
        crate::editor::ops::fill_rect(doc.image_mut(), IRect::new(256, 0, 513, 260), [0; 4]);
        doc.commit_canvas(original.clone());
        assert_eq!(doc.history_bytes(), bytes);
        assert!(matches!(doc.undo[0].change, Change::Selection { .. }));
        doc.viewer_replaced();
        assert_eq!(Arc::strong_count(&original), 1);
        assert!(matches!(doc.undo[0].change, Change::Tiles(_)));
        assert!(doc.undo());
        assert_eq!(*doc.image, expected);
        assert!(doc.redo());
        assert_eq!(doc.image.get_pixel(512, 259).0, [0; 4]);
    }

    #[test]
    fn resized_history_tracks_the_image_held_after_undo_and_redo() {
        let mut doc = Doc::new(noise(5, 4), 100, 1000);
        doc.replace(noise(15, 10));
        assert_eq!(doc.history_bytes(), 80);
        assert!(doc.undo());
        assert_eq!(doc.history_bytes(), 600);
        assert!(doc.redo());
        assert_eq!(doc.history_bytes(), 80);
        doc.replace(noise(2, 2));
        assert_eq!(doc.history_bytes(), 680);
        assert!(doc.undo());
        assert_eq!(doc.history_bytes(), 96);
        assert!(doc.undo());
        assert_eq!(doc.history_bytes(), 616);
        doc.replace(noise(3, 3));
        assert_eq!(doc.history_bytes(), 80);
        assert!(!doc.can_redo());
    }

    #[test]
    fn undoing_an_enlargement_keeps_the_redo_even_if_it_exceeds_the_budget() {
        let mut doc = Doc::new(noise(5, 4), 100, 200);
        paint(&mut doc, IRect::new(0, 0, 2, 2), 0);
        doc.replace(noise(15, 10));
        assert!(doc.undo());
        assert_eq!(doc.history_bytes(), 600);
        assert!(!doc.can_undo() && doc.redacted());
        assert!(doc.redo());
        assert_eq!(doc.history_bytes(), 80);
        assert!(doc.can_undo() && doc.redacted());
    }

    #[test]
    fn limits_drop_oldest_steps() {
        let mut doc = Doc::new(noise(512, 512), 3, 1 << 30);
        for i in 0..5 {
            paint(&mut doc, IRect::new(0, 0, 10, 10), i);
        }
        let mut n = 0;
        while doc.undo() {
            n += 1;
        }
        assert_eq!(n, 3);
        // 打码那一步（v = 0）被丢弃后仍然算打过码
        assert!(doc.redacted());
        let mut small = Doc::new(noise(512, 512), 100, 300_000);
        for i in 1..4 {
            paint(&mut small, IRect::new(0, 0, 300, 300), i);
        }
        // 每一步都超出上限时也至少留一步
        assert_eq!(small.undo.len(), 1);
    }

    #[test]
    fn saved_region_reads_originals() {
        let img = noise(300, 300);
        let mut saved = Saved::default();
        saved.touch(&img, IRect::new(250, 250, 260, 260));
        let mut changed = img.clone();
        changed.put_pixel(255, 255, image::Rgba([1, 2, 3, 4]));
        assert_eq!(saved.original(&changed, 255, 255), img.get_pixel(255, 255).0);
        let r = IRect::new(200, 240, 290, 270);
        let region = saved.region(&changed, r);
        assert_eq!(region, read_tile(&img, r));
        saved.prune(&changed);
        assert_eq!(saved.tiles.len(), 1);
    }
}
