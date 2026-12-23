#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dupdit_core::config::HASH_VERSION;
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 600.0])
            .with_title("DupDit"),
        ..Default::default()
    };
    eframe::run_native(
        "DupDit",
        options,
        Box::new(|_cc| Ok(Box::<DupDitApp>::default())),
    )
}

#[derive(Default)]
struct DupDitApp {}

impl eframe::App for DupDitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.centered_and_justified(|ui| {
            ui.label(format!("DupDit (HASH_VERSION={HASH_VERSION})"));
        });
    }
}
