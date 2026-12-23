# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, nhánh làm việc `m2-ui-foundation`.

## Đang ở đâu

- **Đã xong M0, M1a, M1b**: workspace, testkit, duyệt file, nhận diện trùng tuyệt đối, xếp hạng ảnh.
- Đã có `hash`: dHash64 và dHash256 từ `gray256`, kèm unit tests.
- M1c mới có khung `decode::memory::MemoryBudget` và `decode::resample::AreaResizer`; chưa có bộ giải mã ảnh hoàn chỉnh. Chưa được xác nhận CI cho toàn bộ M1c.
- Người dùng đã gộp nhánh phát triển trước vào `main`. Commit nền mới: `a561913` (`merge: complete M1 testkit, walk, exact, and decode foundations`).
- Đã tạo nhánh riêng `m2-ui-foundation` từ commit nền trên; không làm việc trực tiếp trên `main`.
- Đã bắt đầu khung giao diện egui trong `crates/app/src/main.rs`: 50.000 dòng nhóm giả, mỗi dòng có nhiều cột ảnh giả, ô tick, cuộn ngang riêng theo dòng và thanh công cụ chỉ hiển thị các thao tác chưa bật.
- Đây mới là prototype giao diện. Chưa kết nối dữ liệu quét thật, chọn thư mục, ảnh thumbnail thật, thao tác file, font hệ thống hoặc kiểm tra Telex trên Windows.
- Commit prototype: `c26e0eb`; đã sửa rustfmt sau lần CI đầu thất bại; head hiện tại `3979a6d`.
- CI hiện có run #26 đang chạy trên commit nền `a561913`, **không phải** commit giao diện mới. CI run #31 đang chạy trên commit `3979a6d`: bước format Linux đã xanh; Clippy, test Linux và test/build Windows vẫn đang chạy.

## Việc tiếp theo

1. Xác nhận CI run #26 của commit nền hoàn tất; kiểm tra cả Linux và Windows.
2. Theo dõi CI run #31 cho head `3979a6d`; xử lý mọi lỗi Clippy/test/build trước khi coi prototype là đạt.
3. Tiếp tục M1c theo ROADMAP: decoder JPEG/PNG/TIFF/WebP/BMP, EXIF Orientation và camera EXIF, alpha nền trắng, TIFF 16-bit, kiểm thử ảnh lớn, đo bộ nhớ và thời gian; quyết định AVIF theo ADR-011.
4. Sau khi hoàn tất M1d–M1f, quay lại hoàn thiện M2: Telex, font Segoe UI, hộp thoại chọn thư mục và kéo thả. Người dùng phải thử trên Windows trước khi kết luận egui đạt.

## Việc cần người dùng

- Khi có artifact Windows từ đúng commit giao diện, tải và thử mở cửa sổ; kiểm tra cuộn 50.000 dòng, hiển thị tên tiếng Việt và gõ Telex.
- Các câu hỏi mở trước M6: dùng cá nhân hay phát cho người khác, giấy phép; mặc định Move/Copy; có cần HEIC không.

## Cách chạy và kiểm tra

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p dupdit-app
```

## Môi trường và giới hạn

- Workspace dùng Rust stable và eframe 0.38.1, backend glow.
- Cloud không cài được Windows target; code Windows phải được xác nhận bằng GitHub Actions.
- Cloud không thể mở cửa sổ GUI. Các tương tác, IME Telex và hiệu năng thực tế phải được người dùng thử trên Windows.
- Không dùng dữ liệu thật hoặc đường dẫn riêng tư trong test/commit.

## Vấn đề còn treo

- M1c chưa có decoder thực tế; `MemoryBudget` và `AreaResizer` mới là primitives.
- Dung lượng ảnh xám 256×256 nén và thời gian decode chưa đo.
- AVIF cần kiểm tra khả năng build Windows.
- Telex/IME và font tiếng Việt trên Windows chưa kiểm chứng.
- M2 prototype đã qua bước rustfmt trên Linux; Clippy/test và build Windows chưa có kết quả cuối. Các nút thao tác file đang disabled có chủ đích.

## Nhật ký session

| Session | Ngày | Việc đã làm |
|---|---|---|
| 1–4 | 2026-12-22/23 | Tạo repo, tài liệu, workspace, testkit, walk/exact/rank, hash và primitives đầu tiên của M1c. |
| 5 | 2026-12-23 | Người dùng gộp nhánh trước vào main; tạo `m2-ui-foundation`; thêm prototype danh sách nhóm ảo hóa 50.000 dòng. CI của commit nền đang chạy; prototype chưa được CI xác nhận. |
