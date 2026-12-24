//! 裁剪框的纯几何操作。只调整图片像素范围，不移动或重采样图像。

use super::IRect;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ratio {
    Free,
    #[default]
    Original,
    Square,
    Custom([u16; 2]),
    Photo,
    PhotoPortrait,
    Portrait,
    Landscape,
    Wide,
    Tall,
}

impl Ratio {
    pub(crate) const ALL: [Self; 9] = [Self::Original, Self::Square, Self::Photo, Self::PhotoPortrait, Self::Portrait, Self::Landscape, Self::Wide, Self::Tall, Self::Free];

    pub(crate) fn resolve(self, w: u32, h: u32) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Custom([x, y]) => Some(x.max(1) as f32 / y.max(1) as f32),
            Self::Original => (w > 0 && h > 0).then_some(w as f32 / h as f32),
            Self::Square => Some(1.0),
            Self::Photo => Some(3.0 / 2.0),
            Self::PhotoPortrait => Some(2.0 / 3.0),
            Self::Portrait => Some(3.0 / 4.0),
            Self::Landscape => Some(4.0 / 3.0),
            Self::Wide => Some(16.0 / 9.0),
            Self::Tall => Some(9.0 / 16.0),
        }
    }
}

fn valid_ratio(ratio: Option<f32>) -> Option<f64> {
    ratio.filter(|r| r.is_finite() && *r > 0.0).map(f64::from)
}

/// 两维一起缩小至边界，再取整；小图无法精确表达比例时保留至少一个像素。
fn size(width: f64, height: f64, ratio: Option<f64>, max_w: u32, max_h: u32) -> (u32, u32) {
    if max_w == 0 || max_h == 0 {
        return (0, 0);
    }
    let (mut width, mut height) = (width.max(1.0), height.max(1.0));
    if let Some(ratio) = ratio {
        width = width.max(height * ratio);
        height = width / ratio;
        let scale = (f64::from(max_w) / width).min(f64::from(max_h) / height).min(1.0);
        width *= scale;
        height *= scale;
    }
    (width.round().clamp(1.0, f64::from(max_w)) as u32, height.round().clamp(1.0, f64::from(max_h)) as u32)
}

/// 在给定矩形内居中放下能容纳的最大裁剪框。
pub(crate) fn fit(rect: IRect, ratio: Option<f32>) -> IRect {
    if rect.is_empty() {
        return IRect::EMPTY;
    }
    let (w, h) = size(f64::from(rect.width()), f64::from(rect.height()), valid_ratio(ratio), rect.width(), rect.height());
    IRect::from_size(rect.x0 + (rect.width() - w) / 2, rect.y0 + (rect.height() - h) / 2, w, h)
}

fn coordinate(value: f32, max: u32, fallback: f64) -> f64 {
    if value.is_nan() { fallback } else { f64::from(value).clamp(0.0, f64::from(max)) }
}

/// 方向在跨过锚点时翻转；锚点位于边界时只能朝图片内部拖。
fn positive(delta: f64, anchor: u32, limit: u32, fallback: bool) -> bool {
    if anchor == 0 {
        true
    } else if anchor == limit {
        false
    } else if delta == 0.0 {
        fallback
    } else {
        delta > 0.0
    }
}

fn anchored(anchor: (u32, u32), point: (f32, f32), ratio: Option<f32>, bounds: (u32, u32), direction: (bool, bool)) -> IRect {
    let (w, h) = bounds;
    if w == 0 || h == 0 {
        return IRect::EMPTY;
    }
    let (ax, ay) = (anchor.0.min(w), anchor.1.min(h));
    let dx = coordinate(point.0, w, f64::from(ax)) - f64::from(ax);
    let dy = coordinate(point.1, h, f64::from(ay)) - f64::from(ay);
    let right = positive(dx, ax, w, direction.0);
    let down = positive(dy, ay, h, direction.1);
    let max_w = if right { w - ax } else { ax };
    let max_h = if down { h - ay } else { ay };
    let (nw, nh) = size(dx.abs(), dy.abs(), valid_ratio(ratio), max_w, max_h);
    IRect::from_size(if right { ax } else { ax - nw }, if down { ay } else { ay - nh }, nw, nh)
}

/// 从任意方向拖出新框；纯点击是否保留旧框由调用方决定。
pub(crate) fn draw(anchor: (f32, f32), point: (f32, f32), ratio: Option<f32>, w: u32, h: u32) -> IRect {
    let anchor = (coordinate(anchor.0, w, 0.0).round() as u32, coordinate(anchor.1, h, 0.0).round() as u32);
    anchored(anchor, point, ratio, (w, h), (true, true))
}

/// 控制点与编辑器的八点索引一致，只使用 0、2、4、6 四角；对角位置不动。
pub(crate) fn resize(from: IRect, index: usize, point: (f32, f32), ratio: Option<f32>, w: u32, h: u32) -> IRect {
    let from = from.intersect(&IRect::full(w, h));
    if from.is_empty() {
        return from;
    }
    let (anchor, direction) = match index {
        0 => ((from.x1, from.y1), (false, false)),
        2 => ((from.x0, from.y1), (true, false)),
        4 => ((from.x0, from.y0), (true, true)),
        6 => ((from.x1, from.y0), (false, true)),
        _ => return from,
    };
    anchored(anchor, point, ratio, (w, h), direction)
}

/// 平移整框，保持尺寸并限制在图片内。
pub(crate) fn translate(from: IRect, delta: (f32, f32), w: u32, h: u32) -> IRect {
    let from = from.intersect(&IRect::full(w, h));
    if from.is_empty() {
        return from;
    }
    let shift = |start: u32, delta: f32, max: u32| {
        let delta = if delta.is_nan() { 0.0 } else { f64::from(delta).round() };
        (f64::from(start) + delta).clamp(0.0, f64::from(max)) as u32
    };
    IRect::from_size(shift(from.x0, delta.0, w - from.width()), shift(from.y0, delta.1, h - from.height()), from.width(), from.height())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(rect: IRect, w: u32, h: u32) {
        assert!(!rect.is_empty(), "{rect:?}");
        assert!(rect.x1 <= w && rect.y1 <= h, "{rect:?} outside {w}×{h}");
    }

    fn has_ratio(rect: IRect, ratio: f32) {
        let (w, h) = (rect.width() as f32, rect.height() as f32);
        assert!((w - h * ratio).abs().min((h - w / ratio).abs()) <= 1.0, "{rect:?}, ratio {ratio}");
    }

    #[test]
    fn presets_and_largest_centered_fit() {
        assert_eq!(Ratio::ALL.len(), 9);
        assert_eq!(Ratio::Free.resolve(640, 480), None);
        assert_eq!(Ratio::Original.resolve(640, 480), Some(4.0 / 3.0));
        assert_eq!(Ratio::Original.resolve(0, 0), None);
        let area = IRect::new(100, 50, 900, 650);
        assert_eq!(fit(area, None), area);
        assert_eq!(fit(area, Some(1.0)), IRect::new(200, 50, 800, 650));
        for ratio in Ratio::ALL.into_iter().filter_map(|ratio| ratio.resolve(640, 480)) {
            let rect = fit(area, Some(ratio));
            assert_eq!(rect.intersect(&area), rect);
            assert!(rect.width() == area.width() || rect.height() == area.height());
            assert!((i64::from(rect.x0) + i64::from(rect.x1) - 1000).abs() <= 1);
            assert!((i64::from(rect.y0) + i64::from(rect.y1) - 700).abs() <= 1);
            has_ratio(rect, ratio);
        }
    }

    #[test]
    fn all_four_corners_keep_the_opposite_corner_and_ratio_at_bounds() {
        let from = IRect::new(100, 100, 300, 250);
        for ratio in Ratio::ALL.into_iter().filter_map(|ratio| ratio.resolve(200, 150)) {
            for (index, point, anchor) in [(0, (-500.0, -900.0), (300, 250)), (2, (900.0, -500.0), (100, 250)),
                (4, (900.0, 900.0), (100, 100)), (6, (-500.0, 900.0), (300, 100))] {
                let rect = resize(from, index, point, Some(ratio), 400, 300);
                inside(rect, 400, 300);
                has_ratio(rect, ratio);
                assert!(rect.x0 == anchor.0 || rect.x1 == anchor.0);
                assert!(rect.y0 == anchor.1 || rect.y1 == anchor.1);
            }
        }
        assert_eq!(resize(from, 0, (-100.0, -100.0), None, 400, 300), IRect::new(0, 0, 300, 250));
    }

    #[test]
    fn crossing_the_anchor_flips_the_drag_without_moving_it() {
        let from = IRect::new(100, 100, 200, 200);
        assert_eq!(resize(from, 0, (260.0, 240.0), None, 400, 300), IRect::new(200, 200, 260, 240));
        assert_eq!(resize(from, 0, (260.0, 240.0), Some(1.0), 400, 300), IRect::new(200, 200, 260, 260));
        assert_eq!(resize(from, 4, (40.0, 60.0), Some(1.0), 400, 300), IRect::new(40, 40, 100, 100));
        assert_eq!(resize(from, 3, (300.0, 300.0), None, 400, 300), from);
    }

    #[test]
    fn drawing_backwards_and_beyond_bounds_keeps_ratio() {
        assert_eq!(draw((80.0, 70.0), (10.0, 20.0), None, 100, 100), IRect::new(10, 20, 80, 70));
        assert_eq!(draw((80.0, 70.0), (500.0, 500.0), Some(1.0), 100, 100), IRect::new(80, 70, 100, 90));
        assert_eq!(draw((-50.0, -50.0), (50.0, 30.0), None, 100, 100), IRect::new(0, 0, 50, 30));
    }

    #[test]
    fn translation_clamps_without_changing_dimensions() {
        let from = IRect::new(10, 20, 70, 50);
        assert_eq!(translate(from, (500.0, -500.0), 100, 100), IRect::new(40, 0, 100, 30));
        assert_eq!(translate(from, (-500.0, 500.0), 100, 100), IRect::new(0, 70, 60, 100));
        assert_eq!(translate(from, (0.6, -0.6), 100, 100), IRect::new(11, 19, 71, 49));
        assert_eq!(translate(from, (f32::NAN, f32::NAN), 100, 100), from);
    }

    #[test]
    fn tiny_images_and_degenerate_input_are_nonempty_and_bounded() {
        for (w, h) in [(1, 1), (1, 100), (100, 1), (2, 3), (3, 2)] {
            for ratio in Ratio::ALL.into_iter().map(|ratio| ratio.resolve(w, h)).chain([Some(f32::NAN), Some(f32::INFINITY), Some(0.0), Some(-1.0)]) {
                let full = IRect::full(w, h);
                inside(fit(full, ratio), w, h);
                inside(draw((0.0, 0.0), (0.01, 0.01), ratio, w, h), w, h);
                inside(draw((w as f32, h as f32), (f32::INFINITY, f32::INFINITY), ratio, w, h), w, h);
                for index in [0, 2, 4, 6] {
                    inside(resize(full, index, (f32::NAN, f32::NAN), ratio, w, h), w, h);
                }
            }
        }
        assert_eq!(fit(IRect::EMPTY, Some(1.0)), IRect::EMPTY);
        assert_eq!(draw((0.0, 0.0), (10.0, 10.0), Some(1.0), 0, 10), IRect::EMPTY);
    }
}
