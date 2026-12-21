// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod mascot;
mod settings;
mod theme;

use eframe::egui;

fn main() -> eframe::Result {
    // Agents, HTTP calls and terminals run on tokio; the UI stays on the main thread.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("pantheon-worker")
        .build()
        .expect("tokio runtime");
    let handle = runtime.handle().clone();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Pantheon")
        .with_inner_size([1320.0, 840.0])
        .with_min_inner_size([900.0, 560.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };

    let result =
        eframe::run_native("Pantheon", options, Box::new(move |cc| Ok(Box::new(app::PantheonApp::new(cc, handle)))));
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    result
}
