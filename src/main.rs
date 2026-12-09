#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod diff;
mod document;
mod language;
mod stats;

use app::NJsonApp;
use eframe::egui;
use language::Language;

fn main() -> eframe::Result {
    let language = Language::system();
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/app-icon-flat-1024.png"))
            .expect(language.text(
                "アプリアイコンの読み込みに失敗しました",
                "Failed to load the app icon",
            ));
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
        Box::new(move |cc| Ok(Box::new(NJsonApp::new(cc, language)))),
    )
}
