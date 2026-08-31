#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod diff;
mod document;
mod stats;

use app::NJsonApp;
use eframe::egui;

fn main() -> eframe::Result {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/app-icon-flat-1024.png"))
            .expect("アプリアイコンの読み込みに失敗しました");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("nJSON-Viewer")
            .with_icon(icon)
            .with_inner_size([760.0, 520.0])
            .with_min_inner_size([760.0, 520.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "nJSON-Viewer",
        options,
        Box::new(|cc| Ok(Box::new(NJsonApp::new(cc)))),
    )
}
