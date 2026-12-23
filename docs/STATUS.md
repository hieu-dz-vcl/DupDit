# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, nhánh làm việc `main`.

## Đang ở đâu

- **Đã xong M0, M1a, M1b**: workspace, testkit, duyệt file, nhận diện trùng tuyệt đối, xếp hạng ảnh.
- Đã có `hash`: dHash64 và dHash256 từ `gray256`, kèm unit tests.
- M1c mới có khung `decode::memory::MemoryBudget` và `decode::resample::AreaResizer`; chưa có bộ giải mã ảnh hoàn chỉnh. Chưa được xác nhận CI cho toàn bộ M1c.
- Người dùng đã gộp nhánh phát triển trước vào `main`. Commit nền: `a561913` (`merge: complete M1 testkit, walk, exact, and decode foundations`).
- Prototype M2 được review, sửa lỗi tương thích egui 0.38, rồi gộp vào `main` qua PR #2. Nhánh `m2-ui-foundation` không còn thay đổi riêng so với `main` và đã được bỏ.
- Đã bắt đầu khung giao diện egui trong `crates/app/src/main.rs`: 50.000 dòng nhóm giả, mỗi dòng có nhiều cột ảnh giả, ô tick, cuộn ngang riêng theo dòng và thanh công cụ chỉ hiển thị các thao tác chưa bật.
- Đây mới là prototype giao diện. Chưa kết nối dữ liệu quét thật, chọn thư mục, ảnh thumbnail thật, thao tác file, font hệ thống hoặc kiểm tra Telex trên Windows.
- Review phát hiện CI fail trên prototype vì dùng `TopBottomPanel` không có trong egui 0.38 và `CentralPanel::show_inside` đã deprecated. Đã chuyển sang bố cục trực tiếp trên `Ui`; bỏ ô lọc chưa có chức năng.
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` xanh trên Linux. CI trên PR xanh Linux và Windows; CI sau merge trên commit `2b3526b` cũng xanh cả hai nền tảng.

## Việc tiếp theo

1. Tiếp tục M1c theo ROADMAP: decoder JPEG/PNG/TIFF/WebP/BMP, EXIF Orientation và camera EXIF, alpha nền trắng, TIFF 16-bit, kiểm thử ảnh lớn, đo bộ nhớ và thời gian; quyết định AVIF theo ADR-011.
2. Sau khi hoàn tất M1d–M1f, quay lại hoàn thiện M2: Telex, font Segoe UI, hộp thoại chọn thư mục và kéo thả. Người dùng phải thử trên Windows trước khi kết luận egui đạt.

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
- CI xác nhận prototype build/test được trên Windows; giao diện thực tế, Telex/IME và cuộn 50.000 dòng vẫn cần người dùng thử trên Windows. Các nút thao tác file đang disabled có chủ đích.

## Nhật ký session

| Session | Ngày | Việc đã làm |
|---|---|---|
| 1–4 | 2026-12-22/23 | Tạo repo, tài liệu, workspace, testkit, walk/exact/rank, hash và primitives đầu tiên của M1c. |
| 5 | 2026-12-23 | Gộp prototype giao diện ảo hóa 50.000 dòng vào `main`; sửa API egui 0.38, bỏ ô lọc chưa hoạt động; fmt/Clippy/test Linux và CI Linux/Windows sau merge đều xanh. Xóa nhánh làm việc dư sau khi xác nhận không có commit riêng. |
