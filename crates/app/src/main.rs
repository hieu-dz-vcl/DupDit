#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod scan_worker;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use dupdit_core::file_ops::{
    FileOpOutcome, FileSnapshot, copy_verified, delete_permanent_verified, move_verified,
    trash_verified,
};
use dupdit_core::platform::{default_platform, without_verbatim_prefix};
use eframe::egui;
#[cfg(test)]
use scan_worker::ImageRow;
use scan_worker::{DuplicateGroup, ScanMessage, start_scan_cancellable};

const BEIGE_BG: egui::Color32 = egui::Color32::from_rgb(246, 240, 228);
const ROW_HEIGHT: f32 = 160.0;
const CARD_WIDTH: f32 = 420.0;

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
            // Pin egui's theme preference to Light so OS dark-mode changes
            // cannot replace the app's beige palette.
            cc.egui_ctx.options_mut(|options| {
                options.theme_preference = egui::ThemePreference::Light;
            });
            cc.egui_ctx.set_theme(egui::Theme::Light);
            install_readable_beige_theme(&cc.egui_ctx);
            Ok(Box::new(DupDitApp::default()))
        }),
    )
}

fn install_readable_beige_theme(ctx: &egui::Context) {
    // Ignore the operating system theme so Windows dark mode cannot override the palette.
    ctx.set_theme(egui::Theme::Light);
    let mut style = (*ctx.style_of(egui::Theme::Light)).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.panel_fill = BEIGE_BG;
    style.visuals.window_fill = BEIGE_BG;
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(255, 252, 245);
    style.visuals.faint_bg_color = egui::Color32::from_rgb(238, 230, 214);

    // Text colors
    style.visuals.override_text_color = Some(egui::Color32::from_rgb(48, 43, 36));
    style.visuals.weak_text_color = Some(egui::Color32::from_rgb(104, 91, 74));

    // Warm beige-brown widget backgrounds and borders
    style.visuals.widgets.noninteractive.bg_fill = BEIGE_BG;
    style.visuals.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(148, 134, 112));
    style.visuals.widgets.noninteractive.fg_stroke.color = egui::Color32::from_rgb(58, 51, 42);

    style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(234, 226, 210);
    style.visuals.widgets.inactive.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(175, 162, 140));
    style.visuals.widgets.inactive.fg_stroke.color = egui::Color32::from_rgb(58, 51, 42);

    style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(225, 215, 196);
    style.visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(132, 120, 102));
    style.visuals.widgets.hovered.fg_stroke.color = egui::Color32::from_rgb(35, 31, 25);

    style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(214, 202, 180);
    style.visuals.widgets.active.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(104, 91, 74));
    style.visuals.widgets.active.fg_stroke.color = egui::Color32::from_rgb(35, 31, 25);

    for font in style.text_styles.values_mut() {
        font.size *= 1.5;
    }
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    ctx.set_style_of(egui::Theme::Light, style);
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

#[derive(Debug, Clone)]
enum PendingFileAction {
    Delete,
    Move(PathBuf),
    Copy(PathBuf),
}

#[derive(Debug, Clone)]
struct ConfirmDialog {
    action: PendingFileAction,
    permanent_delete: bool,
    count: usize,
    total_bytes: u64,
}

struct DupDitApp {
    folders: Vec<PathBuf>,
    folder_input: String,
    status: String,
    scanning: bool,
    cancelling: bool,
    receiver: Option<Receiver<ScanMessage>>,
    cancel: Option<Arc<AtomicBool>>,
    groups: Vec<DuplicateGroup>,
    selected: HashSet<PathBuf>,
    textures: HashMap<PathBuf, egui::TextureHandle>,
    summary: String,
    confirm: Option<ConfirmDialog>,
    action_report: String,
    /// Images left in a group whose reference was moved or deleted. They were only
    /// verified against that reference, never against each other (ADR-020).
    unverified: HashSet<PathBuf>,
}
impl Default for DupDitApp {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            folder_input: String::new(),
            status: "Thêm thư mục để bắt đầu.".to_owned(),
            scanning: false,
            cancelling: false,
            receiver: None,
            cancel: None,
            groups: Vec::new(),
            selected: HashSet::new(),
            textures: HashMap::new(),
            summary: String::new(),
            confirm: None,
            action_report: String::new(),
            unverified: HashSet::new(),
        }
    }
}

impl eframe::App for DupDitApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        BEIGE_BG.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive_worker_messages(ui.ctx());
        self.render_confirm_dialog(ui.ctx());

        let panel_frame = egui::Frame::central_panel(ui.style())
            .fill(BEIGE_BG)
            .inner_margin(12.0);

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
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
                    let input_enabled = !self.scanning && self.confirm.is_none();
                    if ui
                        .add_enabled(input_enabled, egui::Button::new("Thêm đường dẫn"))
                        .clicked()
                    {
                        let trimmed = typed_path(&self.folder_input).to_owned();
                        if trimmed.is_empty() {
                            self.status = "Vui lòng nhập đường dẫn thư mục.".to_owned();
                        } else if self.add_folder(PathBuf::from(trimmed)) {
                            self.folder_input.clear();
                        }
                    }
                    if ui
                        .add_enabled(input_enabled, egui::Button::new("Chọn thư mục…"))
                        .clicked()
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
                if !self.scanning && self.confirm.is_none() {
                    for path in dropped {
                        self.add_folder(path);
                    }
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
                            !self.scanning && self.confirm.is_none() && !self.folders.is_empty(),
                            egui::Button::new("Quét ảnh trùng"),
                        )
                        .clicked()
                    {
                        self.begin_scan();
                    }
                    if ui
                        .add_enabled(
                            self.scanning && !self.cancelling,
                            egui::Button::new("Hủy quét"),
                        )
                        .clicked()
                    {
                        self.cancel_scan();
                    }
                    ui.separator();
                    ui.label(format!("{} nhóm", self.groups.len()));
                    ui.label(format!("{} ảnh đã tick", self.selected.len()));
                    if ui
                        .add_enabled(
                            !self.selected.is_empty() && self.confirm.is_none(),
                            egui::Button::new("Bỏ chọn"),
                        )
                        .clicked()
                    {
                        self.selected.clear();
                    }
                });
                let actions_enabled =
                    !self.scanning && self.confirm.is_none() && !self.selected.is_empty();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(actions_enabled, egui::Button::new("Delete selected"))
                        .clicked()
                    {
                        self.confirm = Some(ConfirmDialog {
                            action: PendingFileAction::Delete,
                            permanent_delete: false,
                            count: self.selected.len(),
                            total_bytes: self.selected_bytes(),
                        });
                    }
                    if ui
                        .add_enabled(actions_enabled, egui::Button::new("Move selected"))
                        .clicked()
                        && let Some(dest) = rfd::FileDialog::new().pick_folder()
                    {
                        self.confirm = Some(ConfirmDialog {
                            action: PendingFileAction::Move(dest),
                            permanent_delete: false,
                            count: self.selected.len(),
                            total_bytes: self.selected_bytes(),
                        });
                    }
                    if ui
                        .add_enabled(actions_enabled, egui::Button::new("Copy selected"))
                        .clicked()
                        && let Some(dest) = rfd::FileDialog::new().pick_folder()
                    {
                        self.confirm = Some(ConfirmDialog {
                            action: PendingFileAction::Copy(dest),
                            permanent_delete: false,
                            count: self.selected.len(),
                            total_bytes: self.selected_bytes(),
                        });
                    }
                });
                if !self.action_report.is_empty() {
                    ui.small(&self.action_report);
                }
                if !self.summary.is_empty() {
                    ui.small(&self.summary);
                }
                ui.separator();

                if self.groups.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label("Chưa có kết quả. Chưa tìm thấy phiên bản ảnh nào phù hợp.");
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
            });
    }
}

impl DupDitApp {
    fn add_folder(&mut self, path: PathBuf) -> bool {
        if path.as_os_str().is_empty() {
            self.status = "Vui lòng nhập đường dẫn thư mục.".to_owned();
            return false;
        }
        if !path.is_dir() {
            self.status = format!(
                "Không phải thư mục hoặc không truy cập được: {}",
                path.display()
            );
            false
        } else if self.folders.contains(&path) {
            self.status = "Thư mục này đã có trong danh sách.".to_owned();
            false
        } else {
            self.folders.push(path);
            self.status = "Đã thêm thư mục.".to_owned();
            true
        }
    }
    fn begin_scan(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.groups.clear();
        self.selected.clear();
        self.textures.clear();
        self.summary.clear();
        self.confirm = None;
        self.action_report.clear();
        self.unverified.clear();
        self.status = "Đang khởi động…".to_owned();
        self.scanning = true;
        self.cancelling = false;
        let (receiver, cancel) = start_scan_cancellable(self.folders.clone());
        self.receiver = Some(receiver);
        self.cancel = Some(cancel);
    }
    fn cancel_scan(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
            self.cancelling = true;
            self.status = "Đang hủy quét…".to_owned();
        }
    }

    fn render_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.confirm.take() else {
            return;
        };
        let mut execute = false;
        let mut cancel = false;
        let trash_supported = default_platform().supports_trash();
        let touches_unverified = !self.unverified.is_disjoint(&self.selected);
        let wiped_groups = match dialog.action {
            PendingFileAction::Delete => self.fully_selected_groups(),
            _ => 0,
        };
        let (confirm_label, cancel_label) = if wiped_groups > 0 {
            ("Xóa hết", "Cancel")
        } else {
            ("Xác nhận", "Hủy")
        };

        egui::Window::new("Xác nhận thao tác file")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                match &dialog.action {
                    PendingFileAction::Delete => {
                        let delete_mode = if dialog.permanent_delete {
                            "XÓA VĨNH VIỄN — không qua Thùng rác, không thể hoàn tác"
                        } else {
                            "chuyển vào Thùng rác"
                        };
                        ui.label(format!(
                            "Chuẩn bị xóa {} file đã chọn ({}) ({delete_mode}).",
                            dialog.count,
                            format_bytes(dialog.total_bytes)
                        ));
                        ui.checkbox(
                            &mut dialog.permanent_delete,
                            "Xóa vĩnh viễn (không qua Thùng rác)",
                        );
                        if !trash_supported && !dialog.permanent_delete {
                            ui.label(format!(
                                "Bản này chưa hỗ trợ Thùng rác nên chưa file nào bị xóa. \
                                 Muốn còn lấy lại được, bấm {cancel_label} rồi dùng Move selected.",
                            ));
                        }
                    }
                    PendingFileAction::Move(dest) => {
                        ui.label(format!(
                            "Di chuyển {} file đã chọn ({}) sang:\n{}",
                            dialog.count,
                            format_bytes(dialog.total_bytes),
                            dest.display()
                        ));
                        ui.small("Không ghi đè file trùng tên (tự thêm hậu tố (2), (3)…).");
                    }
                    PendingFileAction::Copy(dest) => {
                        ui.label(format!(
                            "Sao chép {} file đã chọn ({}) sang:\n{}",
                            dialog.count,
                            format_bytes(dialog.total_bytes),
                            dest.display()
                        ));
                        ui.small("Không ghi đè file trùng tên (tự thêm hậu tố (2), (3)…).");
                    }
                }
                if touches_unverified {
                    ui.colored_label(egui::Color32::from_rgb(170, 60, 30), UNVERIFIED_WARNING);
                }
                if wiped_groups > 0 {
                    ui.colored_label(
                        egui::Color32::from_rgb(170, 60, 30),
                        format!(
                            "⚠ {wiped_groups} nhóm bị tick hết ảnh: sẽ không còn lại bản nào \
                             của những ảnh đó."
                        ),
                    );
                }
                let can_confirm = can_confirm(&dialog, trash_supported);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(can_confirm, egui::Button::new(confirm_label))
                        .clicked()
                    {
                        execute = true;
                    }
                    if ui.button(cancel_label).clicked() {
                        cancel = true;
                    }
                });
            });

        if execute {
            self.execute_file_action(dialog);
        } else if !cancel {
            self.confirm = Some(dialog);
        }
    }

    /// Groups with every image ticked: deleting them leaves no version behind.
    fn fully_selected_groups(&self) -> usize {
        self.groups
            .iter()
            .filter(|group| {
                group
                    .images
                    .iter()
                    .all(|image| self.selected.contains(&image.path))
            })
            .count()
    }

    fn selected_bytes(&self) -> u64 {
        let mut seen = HashSet::new();
        self.groups
            .iter()
            .flat_map(|group| &group.images)
            .filter(|image| self.selected.contains(&image.path) && seen.insert(&image.path))
            .fold(0u64, |total, image| total.saturating_add(image.size))
    }

    fn collect_selected_snapshots(&self) -> (Vec<FileSnapshot>, Vec<String>) {
        let mut snapshots = Vec::new();
        let mut errors = Vec::new();
        let mut seen = HashSet::new();
        for group in &self.groups {
            for image in &group.images {
                if !self.selected.contains(&image.path) || !seen.insert(image.path.clone()) {
                    continue;
                }
                if let Some(mtime) = image.mtime {
                    snapshots.push(FileSnapshot {
                        path: image.path.clone(),
                        size: image.size,
                        mtime,
                    });
                } else {
                    errors.push(format!(
                        "{}: thiếu thông tin ngày sửa để kiểm tra an toàn",
                        image.path.display()
                    ));
                }
            }
        }
        (snapshots, errors)
    }

    fn execute_file_action(&mut self, dialog: ConfirmDialog) {
        let (snapshots, mut errors) = self.collect_selected_snapshots();
        let removes_source = !matches!(dialog.action, PendingFileAction::Copy(_));
        let outcome = match &dialog.action {
            PendingFileAction::Copy(dest) => copy_verified(&snapshots, dest),
            PendingFileAction::Move(dest) => move_verified(&snapshots, dest),
            PendingFileAction::Delete if dialog.permanent_delete => {
                delete_permanent_verified(&snapshots)
            }
            PendingFileAction::Delete => {
                let platform = default_platform();
                trash_verified(&snapshots, platform.as_ref())
            }
        };
        let ok_count = outcome.succeeded.len();
        for failure in &outcome.failed {
            errors.push(format!("{}: {}", failure.source.display(), failure.error));
        }
        let fail_count = errors.len();
        self.apply_file_op_outcome(&outcome, removes_source);

        let label = match &dialog.action {
            PendingFileAction::Copy(_) => "Sao chép",
            PendingFileAction::Move(_) => "Di chuyển",
            PendingFileAction::Delete if dialog.permanent_delete => "Xóa vĩnh viễn",
            PendingFileAction::Delete => "Chuyển vào Thùng rác",
        };
        if fail_count == 0 {
            self.status = format!("{label} hoàn tất: {ok_count} file.");
            self.action_report = format!("{label}: thành công {ok_count}, thất bại 0.");
        } else {
            let first = errors
                .first()
                .map(|error| without_verbatim_prefix(error))
                .unwrap_or_default();
            self.status = format!("{label}: {ok_count} thành công, {fail_count} thất bại.");
            self.action_report = format!(
                "{label}: thành công {ok_count}, thất bại {fail_count}. Lỗi đầu tiên: {first}"
            );
        }
    }

    fn apply_file_op_outcome(&mut self, outcome: &FileOpOutcome, removes_source: bool) {
        if !removes_source {
            return;
        }
        let removed: HashSet<&PathBuf> =
            outcome.succeeded.iter().map(|item| &item.source).collect();
        if removed.is_empty() {
            return;
        }
        for path in &removed {
            self.textures.remove(*path);
        }
        for group in &mut self.groups {
            let lost_reference = group
                .images
                .first()
                .is_some_and(|image| removed.contains(&image.path));
            group.images.retain(|image| !removed.contains(&image.path));
            if lost_reference {
                self.unverified
                    .extend(group.images.iter().map(|image| image.path.clone()));
            }
        }
        self.groups.retain(|group| group.images.len() >= 2);
        // A dropped group takes its leftover image off screen; untick it so the
        // selection count and confirm dialog only cover visible rows.
        let visible: HashSet<&PathBuf> = self
            .groups
            .iter()
            .flat_map(|group| &group.images)
            .map(|image| &image.path)
            .collect();
        self.selected.retain(|path| visible.contains(path));
        let duplicate_files: usize = self.groups.iter().map(|group| group.images.len()).sum();
        let reclaimable_bytes: u64 = self
            .groups
            .iter()
            .map(|group| {
                group
                    .images
                    .iter()
                    .skip(1)
                    .fold(0_u64, |sum, image| sum.saturating_add(image.size))
            })
            .fold(0_u64, u64::saturating_add);
        self.summary = format!(
            "Còn lại: {} nhóm · {duplicate_files} ảnh trong nhóm · thu hồi {}",
            self.groups.len(),
            format_bytes(reclaimable_bytes),
        );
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
                    self.unverified.clear();
                    self.status =
                        format!("Đã tìm thấy {} nhóm ảnh cùng nội dung.", self.groups.len());
                }
                ScanMessage::Finished {
                    scanned,
                    groups,
                    duplicate_files,
                    reclaimable_bytes,
                    skipped,
                    elapsed_ms,
                    warning,
                } => {
                    self.scanning = false;
                    self.cancelling = false;
                    self.receiver = None;
                    self.cancel = None;
                    self.status = match warning {
                        Some(warning) => format!("Quét hoàn tất. {warning}"),
                        None => "Quét hoàn tất.".to_owned(),
                    };
                    self.summary = format!(
                        "{scanned} file · {groups} nhóm · {duplicate_files} ảnh trong nhóm · thu hồi {} · bỏ qua {skipped} · {:.2}s",
                        format_bytes(reclaimable_bytes),
                        elapsed_ms as f64 / 1000.0
                    );
                }
                ScanMessage::Cancelled => {
                    self.scanning = false;
                    self.cancelling = false;
                    self.receiver = None;
                    self.cancel = None;
                    self.status = "Đã hủy quét.".to_owned();
                }
                ScanMessage::Failed(error) => {
                    self.scanning = false;
                    self.cancelling = false;
                    self.receiver = None;
                    self.cancel = None;
                    self.status = format!("Quét thất bại: {error}");
                }
            }
        }
        if worker_gone && self.scanning {
            self.scanning = false;
            self.cancelling = false;
            self.receiver = None;
            self.cancel = None;
            self.status = "Quét thất bại: luồng quét đã dừng đột ngột.".to_owned();
        }
        if self.scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }
    fn group_row(&mut self, ui: &mut egui::Ui, index: usize) {
        let line_left = ui.min_rect().left();
        let line_right = ui.max_rect().right();
        let ctx = ui.ctx().clone();
        let Self {
            groups,
            selected,
            textures,
            confirm,
            unverified,
            ..
        } = self;
        let interaction_enabled = confirm.is_none();
        let needs_rescan = groups[index]
            .images
            .iter()
            .any(|image| unverified.contains(&image.path));
        let images = &groups[index].images;
        // Build texture IDs for visible cards without cloning `ImageRow` or
        // its 64×64 preview buffer every frame.
        let mut texture_ids: Vec<Option<egui::TextureId>> = Vec::with_capacity(images.len());
        for image in images {
            let texture_id = image.thumbnail.as_ref().map(|pixels| {
                textures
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
            texture_ids.push(texture_id);
        }

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ROW_HEIGHT - 6.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(format!("Nhóm {:04}", index + 1));
                    if needs_rescan {
                        ui.colored_label(egui::Color32::from_rgb(170, 60, 30), "⚠ Quét lại")
                            .on_hover_text(UNVERIFIED_WARNING);
                    }
                    egui::ScrollArea::horizontal()
                        .id_salt(("group-images", index))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (image_index, (image, texture_id)) in
                                    images.iter().zip(texture_ids.iter()).enumerate()
                                {
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(CARD_WIDTH, ROW_HEIGHT - 12.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let mut checked = selected.contains(&image.path);
                                            if ui
                                                .add_enabled(
                                                    interaction_enabled,
                                                    egui::Checkbox::new(&mut checked, ""),
                                                )
                                                .changed()
                                            {
                                                if checked {
                                                    selected.insert(image.path.clone());
                                                } else {
                                                    selected.remove(&image.path);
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
                                                ui.strong(if needs_rescan {
                                                    "CHƯA XÁC MINH LẠI"
                                                } else if image_index == 0 {
                                                    "BẢN TRÙNG 1"
                                                } else {
                                                    "BẢN TRÙNG"
                                                });
                                                ui.label(format_bytes(image.size));
                                                // One line each: a wrapped long
                                                // path would make the row taller.
                                                // Hovering shows the full text.
                                                ui.add(
                                                    egui::Label::new(
                                                        image
                                                            .path
                                                            .file_name()
                                                            .unwrap_or_default()
                                                            .to_string_lossy(),
                                                    )
                                                    .truncate(),
                                                );
                                                let parent = without_verbatim_prefix(
                                                    &image
                                                        .path
                                                        .parent()
                                                        .unwrap_or(&image.path)
                                                        .to_string_lossy(),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(parent).small(),
                                                    )
                                                    .truncate(),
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
        let line_y = ui.cursor().min.y + 4.0;
        ui.painter().line_segment(
            [
                egui::pos2(line_left, line_y),
                egui::pos2(line_right, line_y),
            ],
            egui::Stroke::new(1.0, egui::Color32::from_rgb(148, 134, 112)),
        );
        // Together with the row and its spacing this must add up to ROW_HEIGHT:
        // `show_rows` places every row at a multiple of it.
        ui.add_space(6.0);
    }
}
const UNVERIFIED_WARNING: &str = "Ảnh chuẩn của nhóm đã bị xóa hoặc chuyển đi. Các ảnh còn lại \
     chưa được xác minh với nhau; hãy quét lại trước khi xóa.";

/// The typed folder without surrounding blanks and quotes: Explorer's "Copy as
/// path" wraps the path in double quotes, which no folder name can contain.
fn typed_path(input: &str) -> &str {
    let text = input.trim();
    text.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .map_or(text, str::trim)
}

/// A trash request on a platform without a Recycle Bin can only fail.
fn can_confirm(dialog: &ConfirmDialog, trash_supported: bool) -> bool {
    !matches!(dialog.action, PendingFileAction::Delete)
        || dialog.permanent_delete
        || trash_supported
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
mod worker_disconnect_tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn disconnected_worker_exits_scanning_state_as_failure() {
        let (sender, receiver) = mpsc::channel::<ScanMessage>();
        let mut app = DupDitApp {
            scanning: true,
            receiver: Some(receiver),
            ..DupDitApp::default()
        };
        drop(sender);
        app.receive_worker_messages(&egui::Context::default());
        assert!(!app.scanning);
        assert!(app.receiver.is_none());
        assert!(app.status.contains("thất bại"));
    }

    #[test]
    fn finished_message_is_not_misreported_when_channel_disconnects() {
        let (sender, receiver) = mpsc::channel();
        let mut app = DupDitApp {
            scanning: true,
            receiver: Some(receiver),
            ..DupDitApp::default()
        };
        sender
            .send(ScanMessage::Finished {
                scanned: 1,
                groups: 0,
                duplicate_files: 0,
                reclaimable_bytes: 0,
                skipped: 0,
                elapsed_ms: 1,
                warning: None,
            })
            .unwrap();
        drop(sender);
        app.receive_worker_messages(&egui::Context::default());
        assert!(!app.scanning);
        assert_eq!(app.status, "Quét hoàn tất.");
    }

    #[test]
    fn scan_warning_stays_visible_after_completion() {
        let (sender, receiver) = mpsc::channel();
        let mut app = DupDitApp {
            scanning: true,
            receiver: Some(receiver),
            ..DupDitApp::default()
        };
        sender
            .send(ScanMessage::Finished {
                scanned: 1,
                groups: 0,
                duplicate_files: 0,
                reclaimable_bytes: 0,
                skipped: 1,
                elapsed_ms: 1,
                warning: Some("Không ghi được skipped.txt".to_owned()),
            })
            .unwrap();
        app.receive_worker_messages(&egui::Context::default());
        assert!(app.status.contains("skipped.txt"), "{}", app.status);
    }

    #[test]
    fn cancelled_message_exits_scanning_state_cleanly() {
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(true));
        let mut app = DupDitApp {
            scanning: true,
            cancelling: true,
            receiver: Some(receiver),
            cancel: Some(cancel),
            ..DupDitApp::default()
        };
        sender.send(ScanMessage::Cancelled).unwrap();
        drop(sender);
        app.receive_worker_messages(&egui::Context::default());
        assert!(!app.scanning);
        assert!(!app.cancelling);
        assert!(app.receiver.is_none());
        assert!(app.cancel.is_none());
        assert_eq!(app.status, "Đã hủy quét.");
    }

    #[test]
    fn apply_file_op_outcome_removes_only_succeeded_sources_when_moving() {
        let one = PathBuf::from("one.png");
        let two = PathBuf::from("two.png");
        let three = PathBuf::from("three.png");
        let mut app = DupDitApp {
            groups: vec![DuplicateGroup {
                images: vec![
                    ImageRow {
                        path: one.clone(),
                        size: 10,
                        mtime: None,
                        thumbnail: None,
                    },
                    ImageRow {
                        path: two.clone(),
                        size: 10,
                        mtime: None,
                        thumbnail: None,
                    },
                    ImageRow {
                        path: three.clone(),
                        size: 10,
                        mtime: None,
                        thumbnail: None,
                    },
                ],
            }],
            selected: HashSet::from([one.clone(), two.clone()]),
            ..DupDitApp::default()
        };
        let outcome = FileOpOutcome {
            succeeded: vec![dupdit_core::file_ops::FileOpSuccess {
                source: one.clone(),
                destination: None,
            }],
            failed: Vec::new(),
        };
        app.apply_file_op_outcome(&outcome, true);
        assert_eq!(app.groups.len(), 1);
        assert_eq!(app.groups[0].images.len(), 2);
        assert!(!app.selected.contains(&one));
        assert!(app.selected.contains(&two));
    }

    #[test]
    fn removing_the_reference_marks_the_rest_of_the_group_unverified() {
        let row = |name: &str| ImageRow {
            path: PathBuf::from(name),
            size: 10,
            mtime: None,
            thumbnail: None,
        };
        let group = |names: [&str; 3]| DuplicateGroup {
            images: names.map(row).to_vec(),
        };
        let mut app = DupDitApp {
            groups: vec![group(["a", "b", "c"]), group(["d", "e", "f"])],
            ..DupDitApp::default()
        };
        let success = |name: &str| dupdit_core::file_ops::FileOpSuccess {
            source: PathBuf::from(name),
            destination: None,
        };
        let outcome = FileOpOutcome {
            succeeded: vec![success("a"), success("e")],
            failed: Vec::new(),
        };
        app.apply_file_op_outcome(&outcome, true);
        assert_eq!(
            app.unverified,
            HashSet::from([PathBuf::from("b"), PathBuf::from("c")])
        );
    }

    #[test]
    fn collapsing_a_group_unticks_its_leftover_image() {
        let row = |name: &str| ImageRow {
            path: PathBuf::from(name),
            size: 10,
            mtime: None,
            thumbnail: None,
        };
        let mut app = DupDitApp {
            groups: vec![DuplicateGroup {
                images: vec![row("a"), row("b")],
            }],
            // Both were ticked; only "a" could be removed.
            selected: HashSet::from([PathBuf::from("a"), PathBuf::from("b")]),
            ..DupDitApp::default()
        };
        let outcome = FileOpOutcome {
            succeeded: vec![dupdit_core::file_ops::FileOpSuccess {
                source: PathBuf::from("a"),
                destination: None,
            }],
            failed: Vec::new(),
        };
        app.apply_file_op_outcome(&outcome, true);
        assert!(app.groups.is_empty());
        assert!(
            app.selected.is_empty(),
            "a hidden image must not stay ticked"
        );
    }

    #[test]
    fn only_groups_with_every_image_ticked_count_as_wiped() {
        let row = |name: &str| ImageRow {
            path: PathBuf::from(name),
            size: 10,
            mtime: None,
            thumbnail: None,
        };
        let mut app = DupDitApp {
            groups: vec![
                DuplicateGroup {
                    images: vec![row("a"), row("b")],
                },
                DuplicateGroup {
                    images: vec![row("c"), row("d")],
                },
            ],
            selected: HashSet::from([PathBuf::from("a"), PathBuf::from("c")]),
            ..DupDitApp::default()
        };
        assert_eq!(app.fully_selected_groups(), 0);
        app.selected.insert(PathBuf::from("b"));
        assert_eq!(app.fully_selected_groups(), 1);
    }

    #[test]
    fn trash_cannot_be_confirmed_without_a_recycle_bin() {
        let mut dialog = ConfirmDialog {
            action: PendingFileAction::Delete,
            permanent_delete: false,
            count: 1,
            total_bytes: 1,
        };
        assert!(!can_confirm(&dialog, false));
        assert!(can_confirm(&dialog, true));
        dialog.permanent_delete = true;
        assert!(can_confirm(&dialog, false));
        dialog.permanent_delete = false;
        dialog.action = PendingFileAction::Move(PathBuf::from("dest"));
        assert!(can_confirm(&dialog, false));
    }

    #[test]
    fn selected_bytes_deduplicates_paths_across_groups() {
        let shared = PathBuf::from("shared.png");
        let other = PathBuf::from("other.png");
        let app = DupDitApp {
            groups: vec![
                DuplicateGroup {
                    images: vec![
                        ImageRow {
                            path: shared.clone(),
                            size: 100,
                            mtime: None,
                            thumbnail: None,
                        },
                        ImageRow {
                            path: other.clone(),
                            size: 50,
                            mtime: None,
                            thumbnail: None,
                        },
                    ],
                },
                DuplicateGroup {
                    images: vec![ImageRow {
                        path: shared.clone(),
                        size: 100,
                        mtime: None,
                        thumbnail: None,
                    }],
                },
            ],
            selected: HashSet::from([shared, other]),
            ..DupDitApp::default()
        };
        assert_eq!(app.selected_bytes(), 150);
    }

    #[test]
    fn empty_folder_input_is_rejected_with_clear_status() {
        let mut app = DupDitApp::default();
        assert!(!app.add_folder(PathBuf::new()));
        assert!(app.folders.is_empty());
        assert_eq!(app.status, "Vui lòng nhập đường dẫn thư mục.");
    }

    #[test]
    fn apply_file_op_outcome_updates_summary_after_removal() {
        let one = PathBuf::from("one.png");
        let two = PathBuf::from("two.png");
        let three = PathBuf::from("three.png");
        let mut app = DupDitApp {
            groups: vec![DuplicateGroup {
                images: vec![
                    ImageRow {
                        path: one.clone(),
                        size: 100,
                        mtime: None,
                        thumbnail: None,
                    },
                    ImageRow {
                        path: two,
                        size: 100,
                        mtime: None,
                        thumbnail: None,
                    },
                    ImageRow {
                        path: three,
                        size: 100,
                        mtime: None,
                        thumbnail: None,
                    },
                ],
            }],
            summary: "stale".to_owned(),
            ..DupDitApp::default()
        };
        let outcome = FileOpOutcome {
            succeeded: vec![dupdit_core::file_ops::FileOpSuccess {
                source: one,
                destination: None,
            }],
            failed: Vec::new(),
        };
        app.apply_file_op_outcome(&outcome, true);
        assert!(app.summary.contains("1 nhóm"));
        assert!(app.summary.contains("2 ảnh"));
        assert!(app.summary.contains("100 B"));
    }
}

#[cfg(test)]
mod typed_path_tests {
    use super::typed_path;

    #[test]
    fn copy_as_path_quotes_are_removed() {
        assert_eq!(typed_path("  \"E:\\Ảnh của tôi\"  "), "E:\\Ảnh của tôi");
        assert_eq!(typed_path(" E:\\a "), "E:\\a");
        assert_eq!(typed_path("\"\""), "");
        assert_eq!(typed_path("\""), "\"");
    }
}

#[cfg(test)]
mod row_layout_tests {
    use super::*;

    #[test]
    fn a_group_row_is_exactly_as_tall_as_the_virtual_list_assumes() {
        let row = |name: &str| ImageRow {
            path: PathBuf::from(name),
            size: 10,
            mtime: None,
            thumbnail: None,
        };
        let long = format!("/{}/{}.jpg", "thư mục rất dài ".repeat(12), "a".repeat(120));
        let mut app = DupDitApp {
            groups: vec![DuplicateGroup {
                images: vec![row(&long), row("/x/b.jpg")],
            }],
            ..DupDitApp::default()
        };
        let ctx = egui::Context::default();
        install_readable_beige_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1180.0, 760.0),
            )),
            ..egui::RawInput::default()
        };
        let mut heights = (0.0, 0.0);
        let mut frame = ctx.run_ui(input, |ui| {
            let top = ui.cursor().min.y;
            app.group_row(ui, 0);
            heights = (
                ui.cursor().min.y - top,
                ROW_HEIGHT + ui.spacing().item_spacing.y,
            );
        });
        frame.textures_delta.clear();
        assert_eq!(heights.0, heights.1);
    }
}
