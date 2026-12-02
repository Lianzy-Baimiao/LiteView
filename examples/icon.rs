//! 从 assets/app.svg 生成 ICO、PNG 和 ICNS：`cargo run --example icon`。

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::ImageEncoder;

fn main() {
    let svg = std::fs::read_to_string("assets/app.svg").expect("assets/app.svg");
    let frames: Vec<IcoFrame> = [16u32, 20, 24, 32, 40, 48, 64, 128, 256]
        .iter()
        .map(|&px| {
            let rgba = liteview::ui::icons::rasterize_color(&svg, px);
            IcoFrame::as_png(&rgba, px, px, image::ExtendedColorType::Rgba8).expect("encode frame")
        })
        .collect();
    let f = std::fs::File::create("assets/app.ico").expect("create app.ico");
    IcoEncoder::new(f).encode_images(&frames).expect("write app.ico");
    let png = |px| {
        let rgba = liteview::ui::icons::rasterize_color(&svg, px);
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(&rgba, px, px, image::ExtendedColorType::Rgba8).expect("encode PNG");
        bytes
    };
    std::fs::write("assets/app.png", png(512)).expect("write app.png");
    // ICNS 的 PNG 图层各自从矢量渲染，16 px 到 Retina 1024 px 都不用放大已有位图。
    let mut layers = Vec::new();
    for (kind, px) in [(b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)] {
        let bytes = png(px);
        layers.extend_from_slice(kind);
        layers.extend_from_slice(&((bytes.len() + 8) as u32).to_be_bytes());
        layers.extend_from_slice(&bytes);
    }
    let mut icns = b"icns".to_vec();
    icns.extend_from_slice(&((layers.len() + 8) as u32).to_be_bytes());
    icns.extend_from_slice(&layers);
    std::fs::write("assets/app.icns", icns).expect("write app.icns");
    println!("assets/app.ico, assets/app.png, assets/app.icns");
}
