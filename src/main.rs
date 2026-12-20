#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

mod anim;
mod app;
mod audio;
mod edit_ops;
mod export;
mod fx;
mod grading;
mod graphics;
mod lumetri;
mod media;
mod model;
mod monitor;
mod project_panel;
mod render;
mod timeline;
mod tools;
mod ui_kit;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("FastCut")
            .with_inner_size([1600.0, 900.0])
            .with_min_inner_size([1100.0, 650.0]),
        ..Default::default()
    };
    eframe::run_native("FastCut", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
