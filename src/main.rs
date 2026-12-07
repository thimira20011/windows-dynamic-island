#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod media;
mod platform;
mod spring;
mod stats;
mod ui;

use app::DynamicIslandApp;
use spring::{CANVAS_HEIGHT, CANVAS_WIDTH};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Windows Dynamic Island")
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_inner_size([CANVAS_WIDTH, CANVAS_HEIGHT]),
        ..Default::default()
    };

    eframe::run_native(
        "Windows Dynamic Island",
        options,
        Box::new(|cc| Ok(Box::new(DynamicIslandApp::new(cc)))),
    )
}
