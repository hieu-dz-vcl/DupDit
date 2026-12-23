#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DupDit")
            .with_inner_size([1024.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native("DupDit", options, Box::new(|_cc| Ok(Box::new(DupDitApp))))
}

#[derive(Default)]
struct DupDitApp;

impl eframe::App for DupDitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("DupDit");
            ui.label("Bản khởi tạo (M0) — giao diện sẽ được xây dựng ở M2.");
        });
    }
}
