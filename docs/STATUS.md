# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, session tiếp tục trên nhánh Gehihi.

## Đang ở đâu

- **Đã xong M0 (Khởi tạo), M1a (`testkit`), M1b (`walk`, `exact`, `rank`).**
- Đã bổ sung `hash` với dHash64 và dHash256 từ `gray256`, có unit test cho ảnh phẳng và gradient.
- Đã sửa integration test Windows: chuẩn hóa đường dẫn kỳ vọng bằng `canonicalize` để khớp dạng long path/8.3 alias mà Windows trả về.
- Đã sửa lỗi định dạng Rust trong `hash.rs` sau khi CI Linux dừng ở bước `cargo fmt`.
- Bắt đầu M1c: thêm `decode::memory::MemoryBudget` (semaphore theo byte, cho phép ảnh lớn chạy độc quyền khi vượt ngân sách) và `decode::resample::AreaResizer` (nhận từng dòng xám, thu nhỏ/trải rộng theo trung bình diện tích về 256×256).
- Hai module M1c có unit tests, nhưng **chưa được CI xác nhận**; hiện chưa có kết quả build/test cho các commit mới nhất.
- Đang ở nhánh `Gehihi`. Các thay đổi đã được commit/push trực tiếp lên nhánh.
- CI run gần nhất đã kiểm tra: Windows test + release build + artifact đều xanh; Linux thất bại riêng ở bước formatting, khiến Clippy/test bị bỏ qua. Các commit mới sau đó chưa trả về workflow run.


## Việc tiếp theo (làm theo thứ tự)

1. **Chạy/xác nhận CI** cho các commit mới nhất (định dạng, Clippy, test Linux; test và build Windows).
2. **Tiếp tục M1c (`decode` + ngân sách bộ nhớ)**:
   - Giải mã theo luồng: JPEG (thu nhỏ DCT), PNG (từng dòng), TIFF (strip/tile, 16-bit, BigTIFF), WebP, BMP; đọc EXIF Orientation và `has_exif` (gồm `DateTimeOriginal` ở Exif sub-IFD `0x8769`).
   - Thu nhỏ trung bình theo vùng về 256×256, ghép alpha nền trắng, 16-bit → 8-bit.
   - `hash`: dHash64 và dHash256 từ `gray256` (đã có module, cần CI xác nhận).
   - Bộ đếm ngân sách bộ nhớ toàn cục (semaphore theo byte) — đã có khung `MemoryBudget`, chờ CI xác nhận.
   - Bộ thu nhỏ trung bình theo vùng — đã có `AreaResizer` nhận từng dòng, chờ CI xác nhận.
   - Đo kích thước `gray256` nén thật và thời gian giải mã trên bộ mẫu; kiểm tra khả năng build AVIF (ADR-011).
3. Sau M1c, sang **M1d** (`cache` SQLite + `skipped.txt`), **M1e** (`matcher`, `verify`, `group`), **M1f** (`Scanner`, CLI `scan`/`bench`).

## Việc cần người dùng

- Khi CI Windows xanh, tải artifact `dupdit-app.exe` từ GitHub Actions (job `Windows (build, test, artifact)`) và xác nhận mở ra cửa sổ trống trên Windows (không lỗi DLL, chữ tiếng Việt hiển thị ổn).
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
| 2 | 2026-12-23 | Dựng workspace, testkit, walk/exact/rank (M0, M1a, M1b). Linux fmt/clippy/test xanh; CI Windows phát hiện sai khác chuẩn hóa đường dẫn trong integration test. |
| 3 | 2026-12-23 | Sửa test path cho Windows; thêm module dHash64/dHash256 và unit test. CI xác nhận Windows test/build thành công; Linux gặp lỗi rustfmt. |
| 4 | 2026-12-23 | Sửa rustfmt; bắt đầu M1c với bộ quản lý ngân sách bộ nhớ và bộ thu nhỏ ảnh theo luồng. Chờ CI xác nhận các commit mới. |
