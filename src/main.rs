mod app;
mod features;
mod platform;
mod shared;
mod ui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "NetWatcher",
        options,
        Box::new(|_creation_context| Ok(Box::new(app::NetWatcherApp::default()))),
    )
}
