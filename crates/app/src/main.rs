#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashSet;

use eframe::egui;

const MOCK_GROUPS: usize = 50_000;
const ROW_HEIGHT: f32 = 126.0;
const THUMB_SIZE: egui::Vec2 = egui::vec2(112.0, 66.0);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DupDit")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "DupDit",
        options,
        Box::new(|_cc| Ok(Box::new(DupDitApp::default()))),
    )
}

struct DupDitApp {
    selected: HashSet<(usize, usize)>,
    filter: String,
}

impl Default for DupDitApp {
    fn default() -> Self {
        Self {
            selected: HashSet::new(),
            filter: String::new(),
        }
    }
}

impl eframe::App for DupDitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("toolbar").show_inside(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("DupDit");
                ui.separator();
                ui.label("Thư mục: chưa chọn");
                ui.add_enabled(false, egui::Button::new("Chọn thư mục"));
                ui.separator();
                ui.label("Lọc:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .desired_width(180.0)
                        .hint_text("Tên file hoặc đường dẫn"),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled(false, egui::Button::new("Delete selected"));
                ui.add_enabled(false, egui::Button::new("Move selected"));
                ui.add_enabled(false, egui::Button::new("Copy selected"));
                ui.separator();
                ui.add_enabled(false, egui::Button::new("Chọn tất cả trừ cột trái"));
                ui.separator();
                ui.label(format!(
                    "Bản xem thử: {MOCK_GROUPS} nhóm · {} ảnh đã tick",
                    self.selected.len()
                ));
            });
        });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.label(
                "Dữ liệu minh họa để kiểm tra cuộn danh sách lớn. Các nút xử lý file chưa được bật.",
            );
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("duplicate-groups")
                .auto_shrink([false, false])
                .show_rows(ui, ROW_HEIGHT, MOCK_GROUPS, |ui, row_range| {
                    for group_index in row_range {
                        self.group_row(ui, group_index);
                    }
                });
        });
    }
}

impl DupDitApp {
    fn group_row(&mut self, ui: &mut egui::Ui, group_index: usize) {
        let image_count = 2 + group_index % 4;

        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ROW_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("#{group_index:05}"));
                    egui::ScrollArea::horizontal()
                        .id_salt(("group-images", group_index))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for image_index in 0..image_count {
                                    self.image_card(ui, group_index, image_index);
                                }
                            });
                        });
                });
            },
        );
        ui.separator();
    }

    fn image_card(&mut self, ui: &mut egui::Ui, group_index: usize, image_index: usize) {
        let selected_key = (group_index, image_index);
        let mut checked = self.selected.contains(&selected_key);

        ui.allocate_ui_with_layout(
            egui::vec2(174.0, ROW_HEIGHT - 8.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                let (rect, _) = ui.allocate_exact_size(THUMB_SIZE, egui::Sense::hover());
                let shade = 90 + ((group_index + image_index * 23) % 100) as u8;
                ui.painter().rect_filled(
                    rect,
                    4.0,
                    egui::Color32::from_rgb(shade / 2, shade, 180),
                );
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut checked, "").changed() {
                        if checked {
                            self.selected.insert(selected_key);
                        } else {
                            self.selected.remove(&selected_key);
                        }
                    }
                    if image_index == 0 {
                        ui.strong("ẢNH CHUẨN");
                    } else {
                        ui.label(format!("{} KB", 820 / (image_index + 1)));
                    }
                });
                ui.label(format!(
                    "Anh_mau_{group_index:05}_{image_index}.jpg"
                ));
                ui.small(format!(
                    "E:\\AnhMau\\Nhom_{group_index:05}"
                ));
            },
        );
    }
}
