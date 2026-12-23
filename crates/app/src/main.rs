#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui;

const MOCK_GROUPS: usize = 50_000;
const ROW_HEIGHT: f32 = 126.0;
const THUMB_SIZE: egui::Vec2 = egui::Vec2::new(112.0, 66.0);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DupDit")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([760.0, 480.0]),
        system_font_fallback: true,
        ..Default::default()
    };

    eframe::run_native(
        "DupDit",
        options,
        Box::new(|cc| {
            install_segoe_ui_font(&cc.egui_ctx);
            Ok(Box::new(DupDitApp::default()))
        }),
    )
}

/// Use the standard Windows UI font for a consistent native appearance.
#[cfg(target_os = "windows")]
fn install_segoe_ui_font(ctx: &egui::Context) {
    use std::sync::Arc;

    let font_path = std::path::Path::new(r"C:\Windows\Fonts\segoeui.ttf");
    let Ok(bytes) = std::fs::read(font_path) else {
        // Keep egui's built-in/system fallback if Segoe UI is unavailable.
        return;
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "segoe_ui".to_owned(),
        Arc::new(egui::FontData::from_owned(bytes)),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "segoe_ui".to_owned());
    ctx.set_fonts(fonts);
}

#[cfg(not(target_os = "windows"))]
fn install_segoe_ui_font(_ctx: &egui::Context) {}

struct DupDitApp {
    selected: HashSet<(usize, usize)>,
    folders: Vec<PathBuf>,
    folder_input: String,
    folder_status: String,
    telex_input: String,
}

impl Default for DupDitApp {
    fn default() -> Self {
        Self {
            selected: HashSet::default(),
            folders: Vec::new(),
            folder_input: String::new(),
            folder_status: String::from("Kéo thả thư mục vào cửa sổ hoặc nhập đường dẫn."),
            telex_input: String::from("Gõ thử Telex: tieengs Vieetj"),
        }
    }
}

impl eframe::App for DupDitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let dropped_paths = ui.ctx().input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        for path in dropped_paths {
            self.add_folder(path);
        }

        let dragging_files = ui.ctx().input(|input| !input.raw.hovered_files.is_empty());

        ui.horizontal_wrapped(|ui| {
            ui.heading("DupDit");
            ui.separator();
            ui.label(format!("Thư mục đã thêm: {}", self.folders.len()));
            ui.label(&self.folder_status);
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Thư mục");
            ui.add(
                egui::TextEdit::singleline(&mut self.folder_input)
                    .desired_width(360.0)
                    .hint_text(r"C:\Ảnh cần quét"),
            );
            if ui.button("Thêm đường dẫn").clicked() {
                self.add_folder(PathBuf::from(&self.folder_input));
            }
            if ui.button("Chọn thư mục...").clicked() {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    self.add_folder(path);
                }
            }
        });

        if !self.folders.is_empty() {
            let mut remove_index = None;
            ui.collapsing("Danh sách thư mục đã chọn", |ui| {
                for (index, folder) in self.folders.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(folder.display().to_string());
                        if ui.small_button("Bỏ").clicked() {
                            remove_index = Some(index);
                        }
                    });
                }
            });
            if let Some(index) = remove_index {
                self.folders.remove(index);
                self.folder_status = String::from("Đã bỏ thư mục khỏi danh sách.");
            }
        }

        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(false, egui::Button::new("Delete selected"));
            ui.add_enabled(false, egui::Button::new("Move selected"));
            ui.add_enabled(false, egui::Button::new("Copy selected"));
            ui.separator();
            ui.add_enabled(false, egui::Button::new("Chọn tất cả trừ cột trái"));
            ui.separator();
            ui.label(format!("{} ảnh đã tick", self.selected.len()));
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Thử gõ tiếng Việt (Telex):");
            ui.add(
                egui::TextEdit::singleline(&mut self.telex_input)
                    .desired_width(360.0)
                    .hint_text("Gõ tiếng Việt có dấu"),
            );
            ui.separator();
            ui.label(format!("Bản xem thử: {MOCK_GROUPS} nhóm"));
        });

        ui.separator();
        ui.label("Kéo thả thư mục vào cửa sổ hoặc nhập đường dẫn phía trên. Chưa bắt đầu quét.");
        ui.separator();

        egui::ScrollArea::vertical()
            .id_salt("duplicate-groups")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, MOCK_GROUPS, |ui, row_range| {
                for group_index in row_range {
                    self.group_row(ui, group_index);
                }
            });

        if dragging_files {
            let rect = ui.max_rect();
            ui.painter().rect_filled(
                rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(30, 120, 210, 36),
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Thả thư mục để thêm",
                egui::FontId::proportional(24.0),
                ui.visuals().text_color(),
            );
        }
    }
}

impl DupDitApp {
    fn add_folder(&mut self, path: PathBuf) {
        if !path.is_dir() {
            self.folder_status = format!(
                "Không phải thư mục hoặc không truy cập được: {}",
                path.display()
            );
            return;
        }

        if self.folders.contains(&path) {
            self.folder_status = String::from("Thư mục này đã có trong danh sách.");
            return;
        }

        self.folders.push(path);
        self.folder_status = String::from("Thư mục đã thêm; chưa bắt đầu quét.");
    }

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
                ui.painter()
                    .rect_filled(rect, 4.0, egui::Color32::from_rgb(shade / 2, shade, 180));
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
                ui.label(format!("Ảnh_có_dấu_{group_index:05}_{image_index}.jpg"));
                ui.small(format!("E:\\Ảnh mẫu\\Nhóm_{group_index:05}"));
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::DupDitApp;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(label: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after UNIX_EPOCH")
            .as_nanos();
        std::env::temp_dir().join(format!("dupdit-{label}-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn add_folder_ignores_exact_duplicates() {
        let path = unique_temp_path("folder");
        std::fs::create_dir_all(&path).expect("create test directory");

        let mut app = DupDitApp::default();
        app.add_folder(path.clone());
        app.add_folder(path.clone());

        assert_eq!(app.folders.len(), 1);
        assert_eq!(app.folders[0], path);

        std::fs::remove_dir_all(path).expect("remove test directory");
    }

    #[test]
    fn add_folder_rejects_a_file() {
        let path = unique_temp_path("file");
        std::fs::write(&path, b"not a directory").expect("create test file");

        let mut app = DupDitApp::default();
        app.add_folder(path.clone());

        assert!(app.folders.is_empty());
        assert!(app.folder_status.contains("Không phải thư mục"));

        std::fs::remove_file(path).expect("remove test file");
    }
}
