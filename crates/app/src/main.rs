#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod scan_worker;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui;
use scan_worker::{DuplicateGroup, ImageRow, ScanMessage, start_scan};

const ROW_HEIGHT: f32 = 112.0;
const CARD_WIDTH: f32 = 310.0;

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

#[cfg(target_os = "windows")]
fn install_segoe_ui_font(ctx: &egui::Context) {
    use std::sync::Arc;
    let path = std::path::Path::new(r"C:\Windows\Fonts\segoeui.ttf");
    let Ok(bytes) = std::fs::read(path) else {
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
    folders: Vec<PathBuf>,
    folder_input: String,
    status: String,
    scanning: bool,
    receiver: Option<Receiver<ScanMessage>>,
    groups: Vec<DuplicateGroup>,
    selected: HashSet<PathBuf>,
    textures: HashMap<PathBuf, egui::TextureHandle>,
    summary: String,
}
impl Default for DupDitApp {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            folder_input: String::new(),
            status: "Thêm thư mục để bắt đầu.".to_owned(),
            scanning: false,
            receiver: None,
            groups: Vec::new(),
            selected: HashSet::new(),
            textures: HashMap::new(),
            summary: String::new(),
        }
    }
}

impl eframe::App for DupDitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive_worker_messages(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            ui.heading("DupDit");
            ui.separator();
            ui.label(&self.status);
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Thư mục");
            ui.add(
                egui::TextEdit::singleline(&mut self.folder_input)
                    .desired_width(360.0)
                    .hint_text(r"C:\Ảnh cần quét"),
            );
            if ui.button("Thêm đường dẫn").clicked() {
                self.add_folder(PathBuf::from(self.folder_input.trim()));
            }
            if ui.button("Chọn thư mục…").clicked()
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.add_folder(path);
            }
        });
        let dropped = ui.ctx().input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        for path in dropped {
            self.add_folder(path);
        }

        if !self.folders.is_empty() {
            let mut remove = None;
            ui.collapsing(
                format!("Thư mục đã chọn ({})", self.folders.len()),
                |ui| {
                    for (index, folder) in self.folders.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(folder.display().to_string());
                            if ui.small_button("Bỏ").clicked() {
                                remove = Some(index);
                            }
                        });
                    }
                },
            );
            if let Some(index) = remove {
                self.folders.remove(index);
            }
        }

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.scanning && !self.folders.is_empty(),
                    egui::Button::new("Quét ảnh trùng"),
                )
                .clicked()
            {
                self.begin_scan();
            }
            ui.separator();
            ui.label(format!("{} nhóm", self.groups.len()));
            ui.label(format!("{} ảnh đã tick", self.selected.len()));
            if ui.button("Bỏ chọn").clicked() {
                self.selected.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(false, egui::Button::new("Delete selected"));
            ui.add_enabled(false, egui::Button::new("Move selected"));
            ui.add_enabled(false, egui::Button::new("Copy selected"));
            ui.label("Thao tác file sẽ được bật sau khi hoàn tất lớp kiểm tra an toàn.");
        });
        if !self.summary.is_empty() {
            ui.small(&self.summary);
        }
        ui.separator();

        if self.groups.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label("Chưa có kết quả. Chế độ hiện tại tìm file giống hệt từng byte.");
            });
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("duplicate-groups")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, self.groups.len(), |ui, range| {
                for index in range {
                    self.group_row(ui, index);
                }
            });
    }
}

impl DupDitApp {
    fn add_folder(&mut self, path: PathBuf) {
        if !path.is_dir() {
            self.status = format!(
                "Không phải thư mục hoặc không truy cập được: {}",
                path.display()
            );
        } else if self.folders.contains(&path) {
            self.status = "Thư mục này đã có trong danh sách.".to_owned();
        } else {
            self.folders.push(path);
            self.status = "Đã thêm thư mục.".to_owned();
        }
    }
    fn begin_scan(&mut self) {
        self.groups.clear();
        self.selected.clear();
        // Previews are keyed by path: drop the previous scan's textures so they
        // neither pile up across scans nor show stale pixels for changed files.
        self.textures.clear();
        self.summary.clear();
        self.status = "Đang khởi động…".to_owned();
        self.scanning = true;
        self.receiver = Some(start_scan(self.folders.clone()));
    }
    fn receive_worker_messages(&mut self, ctx: &egui::Context) {
        let mut messages = Vec::new();
        let mut worker_gone = false;
        if let Some(rx) = &self.receiver {
            loop {
                match rx.try_recv() {
                    Ok(message) => messages.push(message),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        worker_gone = true;
                        break;
                    }
                }
            }
        }
        for message in messages {
            match message {
                ScanMessage::Status(s) => self.status = s,
                ScanMessage::Groups(groups) => {
                    self.groups = groups;
                    self.selected.clear();
                    self.status = format!("Đã tìm thấy {} nhóm trùng byte.", self.groups.len());
                }
                ScanMessage::Finished {
                    scanned,
                    groups,
                    duplicate_files,
                    reclaimable_bytes,
                    skipped,
                    elapsed_ms,
                } => {
                    self.scanning = false;
                    self.receiver = None;
                    self.status = "Quét hoàn tất.".to_owned();
                    self.summary = format!(
                        "{scanned} file · {groups} nhóm · {duplicate_files} file trùng · thu hồi {} · bỏ qua {skipped} · {:.2}s",
                        format_bytes(reclaimable_bytes),
                        elapsed_ms as f64 / 1000.0
                    );
                }
                ScanMessage::Failed(error) => {
                    self.scanning = false;
                    self.receiver = None;
                    self.status = format!("Quét thất bại: {error}");
                }
            }
        }
        // The worker ended without `Finished`/`Failed` (e.g. it panicked): do not
        // leave the UI waiting on a scan that can never complete.
        if worker_gone && self.scanning {
            self.scanning = false;
            self.receiver = None;
            self.status = "Quét thất bại: luồng quét đã dừng đột ngột.".to_owned();
        }
        if self.scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }
    fn group_row(&mut self, ui: &mut egui::Ui, index: usize) {
        // Clone only the visible row's small metadata/preview buffers. The list
        // itself remains virtualized, so off-screen groups allocate no textures.
        let images = self.groups[index].images.clone();
        let ctx = ui.ctx().clone();
        let mut cards: Vec<(ImageRow, Option<egui::TextureId>)> = Vec::with_capacity(images.len());
        for image in images {
            let texture_id = image.thumbnail.as_ref().map(|pixels| {
                self.textures
                    .entry(image.path.clone())
                    .or_insert_with(|| {
                        ctx.load_texture(
                            format!("preview:{}", image.path.display()),
                            egui::ColorImage::from_gray([64, 64], pixels.as_ref()),
                            egui::TextureOptions::LINEAR,
                        )
                    })
                    .id()
            });
            cards.push((image, texture_id));
        }

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ROW_HEIGHT - 6.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(format!("Nhóm {:04}", index + 1));
                    egui::ScrollArea::horizontal()
                        .id_salt(("group-images", index))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (image_index, (image, texture_id)) in cards.iter().enumerate() {
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(CARD_WIDTH, ROW_HEIGHT - 12.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let mut checked = self.selected.contains(&image.path);
                                            if ui.checkbox(&mut checked, "").changed() {
                                                if checked {
                                                    self.selected.insert(image.path.clone());
                                                } else {
                                                    self.selected.remove(&image.path);
                                                }
                                            }
                                            if let Some(texture_id) = texture_id {
                                                ui.image((*texture_id, egui::vec2(64.0, 64.0)));
                                            } else {
                                                ui.allocate_ui(egui::vec2(64.0, 64.0), |ui| {
                                                    ui.centered_and_justified(|ui| {
                                                        ui.weak("No preview");
                                                    });
                                                });
                                            }
                                            ui.vertical(|ui| {
                                                ui.strong(if image_index == 0 {
                                                    "BẢN TRÙNG 1"
                                                } else {
                                                    "BẢN TRÙNG"
                                                });
                                                ui.label(format_bytes(image.size));
                                                ui.label(
                                                    image
                                                        .path
                                                        .file_name()
                                                        .unwrap_or_default()
                                                        .to_string_lossy(),
                                                );
                                                ui.small(
                                                    image
                                                        .path
                                                        .parent()
                                                        .unwrap_or(&image.path)
                                                        .display()
                                                        .to_string(),
                                                );
                                            });
                                        },
                                    );
                                    ui.separator();
                                }
                            });
                        });
                },
            );
        });
        ui.separator();
    }
}
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_vanished_worker_does_not_leave_the_ui_scanning_forever() {
        let (sender, receiver) = mpsc::channel::<ScanMessage>();
        let mut app = DupDitApp {
            scanning: true,
            receiver: Some(receiver),
            ..DupDitApp::default()
        };
        drop(sender); // worker thread died without Finished/Failed

        app.receive_worker_messages(&egui::Context::default());

        assert!(!app.scanning);
        assert!(app.receiver.is_none());
        assert!(app.status.contains("thất bại"), "{}", app.status);
    }

    #[test]
    fn a_normal_finish_is_not_reported_as_a_failure() {
        let (sender, receiver) = mpsc::channel();
        let mut app = DupDitApp {
            scanning: true,
            receiver: Some(receiver),
            ..DupDitApp::default()
        };
        sender
            .send(ScanMessage::Finished {
                scanned: 3,
                groups: 1,
                duplicate_files: 2,
                reclaimable_bytes: 10,
                skipped: 0,
                elapsed_ms: 5,
            })
            .unwrap();
        drop(sender); // the worker thread exits right after Finished

        app.receive_worker_messages(&egui::Context::default());

        assert!(!app.scanning);
        assert_eq!(app.status, "Quét hoàn tất.");
    }

    #[test]
    fn starting_a_new_scan_drops_previous_preview_textures() {
        // A private empty folder keeps this test away from real data.
        let root = std::env::temp_dir().join(format!(
            "dupdit-app-textures-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();

        let ctx = egui::Context::default();
        let mut app = DupDitApp::default();
        app.textures.insert(
            PathBuf::from("old.jpg"),
            ctx.load_texture(
                "preview:old",
                egui::ColorImage::from_gray([1, 1], &[0]),
                egui::TextureOptions::LINEAR,
            ),
        );
        app.add_folder(root.clone());

        app.begin_scan();
        assert!(app.textures.is_empty());

        // Let the worker finish before removing the folder it is scanning.
        if let Some(receiver) = app.receiver.take() {
            receiver.into_iter().for_each(drop);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
