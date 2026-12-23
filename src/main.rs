mod app;
mod model;
mod platform;
mod services;
mod storage;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Desktop Utilities")
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([980.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Desktop Utilities",
        options,
        Box::new(|creation_context| Ok(Box::new(app::DesktopUtilitiesApp::new(creation_context)))),
    )
}
