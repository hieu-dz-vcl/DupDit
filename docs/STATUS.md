# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, kết thúc session 2 (M0, M1a, M1b).

## Đang ở đâu

- **Đã xong code cục bộ cho M0 (Khởi tạo), M1a (`testkit`), và M1b (`walk`, `exact`, `rank`).**
- Kiểm tra trên Linux: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, và `cargo test --workspace` (17/17 test) đều xanh, không cảnh báo.
- Đang ở nhánh `Gehihi` (tracking `origin/Gehihi`). Chưa commit/push trong session này (hoặc sẵn sàng push để kích hoạt CI).
- Chưa xác nhận build Windows trên GitHub Actions (cần push lên GitHub và kiểm tra artifact `dupdit-app.exe`).

## Việc tiếp theo (làm theo thứ tự)

1. Push commit M0/M1a/M1b để CI chạy cả `ubuntu-latest` và `windows-latest`, kiểm tra artifact `dupdit-app.exe` trên Windows.
2. **M1c (`decode` + `hash` + ngân sách bộ nhớ)**:
   - Giải mã theo luồng: JPEG (thu nhỏ DCT), PNG (từng dòng), TIFF (strip/tile, 16-bit, BigTIFF), WebP, BMP; đọc EXIF Orientation và `has_exif` (gồm `DateTimeOriginal` ở Exif sub-IFD `0x8769`).
   - Thu nhỏ trung bình theo vùng về 256×256, ghép alpha nền trắng, 16-bit → 8-bit.
   - `hash`: dHash64 và dHash256 từ `gray256`.
   - Bộ đếm ngân sách bộ nhớ toàn cục (semaphore theo byte).
   - Đo kích thước `gray256` nén thật và thời gian giải mã trên bộ mẫu; kiểm tra khả năng build AVIF (ADR-011).
3. Sang **M1d** (`cache` SQLite + `skipped.txt`), **M1e** (`matcher`, `verify`, `group`), **M1f** (`Scanner`, CLI `scan`/`bench`).

## Việc cần người dùng

- Sau khi push, tải artifact `dupdit-app.exe` từ GitHub Actions (job `Windows (build, test, artifact)`) và xác nhận mở ra cửa sổ trống trên Windows (không lỗi DLL, chữ tiếng Việt hiển thị ổn).
- Xác nhận có muốn gộp/đẩy nhánh `Gehihi` vào `main` hay giữ làm nhánh chính.
- Các câu hỏi mở chưa gấp: repo public hay private, giấy phép (ADR-015); mặc định Move/Copy ở SPEC mục 6; có cần HEIC không.

## Cách chạy lại

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p dupdit-cli -- exact <thư_mục...>
```

## Môi trường cloud đã kiểm tra

- Session 2: `rustc`/`cargo` **1.100.0 stable**, máy x86_64 **4 nhân**, 15GB RAM, ~85GB đĩa trống. `crates.io` truy cập bình thường.
- Có sẵn `libsqlite3-dev`, `libxcb1-dev`, `libwayland-*`, `pkg-config`, `cmake`, `gcc`, `clang`.
- `dupdit-app` biên dịch sạch với `eframe 0.38.1` (backend `glow`, `system_fonts`, `wayland`, `x11`). Lưu ý `eframe 0.38` dùng `App::ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)` thay cho `App::update`.
- Không cài được target Windows trong môi trường cloud (`static.rust-lang.org` bị chặn ở session 1); code `cfg(windows)` được kiểm tra trên GitHub Actions `windows-latest`.

## Vấn đề, rủi ro đang treo

- **Code `cfg(windows)`** (`crates/core/src/platform/windows.rs`) chưa được biên dịch thử trên máy Windows — sẽ kiểm tra ngay khi CI chạy.
- **Dung lượng cache `gray256`**: chưa biết thực tế; cần đo ngay ở M1c (ARCHITECTURE mục 6).
- **Case 2 trong `testkit`** (WebP 2000×1500 nhẹ hơn JPG 1200×900): chưa kiểm tra chặt rằng file WebP luôn nhẹ hơn JPG trên mọi kích thước/nội dung; cần rà soát khi kiểm thử M1e.
- **Gõ tiếng Việt trong egui trên Windows** chưa kiểm chứng; có thể buộc đổi thư viện giao diện (ADR-002). Thử sớm ở M2.
- **AVIF** có thể khó build trên Windows (ADR-011).
- **Gom nhóm gia tăng và `group_batch`** cần kiểm chứng và quyết định bước "settle" ở M1e (ARCHITECTURE mục 7).
- **Ngưỡng so khớp** (10, 4×, 8.5) cần dữ liệu thật ở M7.

## Nhật ký session

| Session | Ngày | Việc đã làm |
|---|---|---|
| 1 | 2026-12-22/23 | Tạo repo, kiểm tra truy cập/push. Đọc `DupScanner_SPEC.html`. Viết toàn bộ tài liệu định hướng (CLAUDE.md, SPEC, ARCHITECTURE, ROADMAP, DECISIONS, STATUS). Kiểm tra môi trường Rust trên cloud. |
| 2 | 2026-12-23 | Dựng Cargo workspace 4 crate (`core`, `testkit`, `cli`, `app`), `rust-toolchain.toml`, `rustfmt.toml`, `.github/workflows/ci.yml` (**M0**). Xây dựng `dupdit-testkit` với bộ sinh ảnh tổng hợp, tiêm EXIF APP1, bộ nghiệm thu SPEC mục 8 và `FolderFingerprint` (**M1a**). Cài đặt `rank`, `walk`, `exact` trong `dupdit-core`, lệnh `dupdit exact` trong `dupdit-cli` và integration test bất biến chỉ đọc (**M1b**). `fmt`, `clippy -D warnings`, `cargo test --workspace` (17/17) đều xanh. |
