//! 界面：设计变量与样式、系统字体、图标、自绘控件。

pub mod fonts;
pub mod icons;
pub mod theme;
pub mod widgets;

/// 无渲染器的界面测试只检查布局和交互，显式丢弃这一帧的纹理上传和释放请求。
#[cfg(test)]
pub(crate) fn test_frame(ctx: &egui::Context, input: egui::RawInput, ui: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, ui);
    output.textures_delta.clear();
    output
}
