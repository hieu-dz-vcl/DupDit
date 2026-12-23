# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, sau khi merge PR #3.

## Đang ở đâu

- **Đã có trên main: M0, M1a, M1b và prototype M2**: workspace, testkit, duyệt file, nhận diện trùng tuyệt đối, xếp hạng ảnh; prototype egui ảo hóa 50.000 dòng đã gộp qua PR #2.
- **PR #3 đã squash-merge vào main** tại commit `7f3862a966780c3140047349706c57c95ec9fd4a`.
- CI của PR #3 xanh trên head `877e9abc`: Linux fmt/Clippy/tests; Windows tests, Release build và upload artifact đều thành công.
- Decoder nền tảng hiện có: JPEG reduced-IDCT 1/2, 1/4, 1/8; PNG đọc theo dòng (Adam7 dùng full-frame fallback); TIFF strips chuyển từng hàng vào resizer, tiles dùng buffer cho một hàng tile; WebP/BMP full-frame.
- Đã giữ lại `MemoryBudget` RAII, `AreaResizer`, EXIF Orientation, alpha, TIFF 16-bit, BigTIFF theo khả năng crate, và testkit.
- Buffer lớn được xin ngân sách trước khi cấp phát; lỗi cấp phát được trả về thay vì panic. Chốt an toàn hiện tại là 2 GiB cho một buffer lớn.
- Artifact Windows `dupdit-app-windows-x64` được tạo từ CI run #51280592985; hết hạn 2027-03-23.

## Nhánh M2 font Windows

- Nhánh `feat/windows-segoe-font`: dùng Segoe UI từ `C:\Windows\Fonts\segoeui.ttf`; nếu không đọc được thì giữ fallback mặc định của egui. Đã thêm hộp thoại chọn thư mục bằng `rfd`, kéo thả, danh sách thư mục có thể bỏ từng mục và bỏ qua đường dẫn trùng chính xác mà không canonicalize, tránh vô tình đi theo symlink/junction; có unit test cho đường dẫn trùng và trường hợp chọn nhầm file.
- Checklist nghiệm thu thủ công Windows: `docs/WINDOWS-UI-CHECKLIST.md`.
- Chưa xác nhận Windows CI, hộp thoại thư mục và hiển thị Telex/tên file tiếng Việt trên máy Windows thực tế. `rfd` được khai báo trong workspace; `Cargo.lock` chưa được tái tạo trong nhánh này vì môi trường GitHub connector không chạy được Cargo. Cần cập nhật lockfile trước khi merge.

## Việc tiếp theo

1. Hoàn tất nghiệm thu M1c bằng benchmark RAM/thời gian trên ảnh thật, đặc biệt ảnh 172 triệu pixel.
2. Kiểm tra JPEG progressive/CMYK/YCCK bằng bộ mẫu thực tế.
3. Rà lại các đường còn cần buffer lớn: PNG Adam7, TIFF một strip lớn, WebP/BMP; đánh giá chốt an toàn 2 GiB.
4. Xử lý hoặc giữ backlog rõ ràng: TIFF planar-separated chưa hỗ trợ; AVIF chưa bật; JPEG grayscale 16-bit/lossless chưa hỗ trợ.
5. Sau khi M1c đạt tiêu chí, tiếp tục M1d SQLite cache.

## Việc cần người dùng

- **Hiện tại chưa cần thao tác gì.** Các phần code và CI có thể tiếp tục được xử lý trên nhánh riêng.
- Khi cần thử UI/IME trên Windows, sẽ có yêu cầu cụ thể kèm artifact và commit tương ứng.

## Cách chạy và kiểm tra

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p dupdit-app
```

## Môi trường và giới hạn

- Workspace dùng Rust stable và eframe 0.38.1, backend glow.
- Cloud không thể mở cửa sổ GUI. Telex/IME, font tiếng Việt và hiệu năng UI thực tế phải được thử trên Windows.
- Không dùng dữ liệu thật hoặc đường dẫn riêng tư trong test/commit.
- Quét phải chỉ đọc; test thao tác phá hủy chỉ được chạy trong thư mục tạm do test tạo.

## Vấn đề còn treo

- M1c chưa nghiệm thu trên ảnh thật cỡ 172 MP; chưa có benchmark RAM/thời gian.
- PNG Adam7, TIFF một strip lớn, WebP và BMP còn đường giải mã có bộ đệm phụ thuộc kích thước ảnh/chunk.
- Một buffer đơn lớn hơn 2 GiB bị từ chối để tránh cấp phát không kiểm soát.
- TIFF planar-separated chưa hỗ trợ; AVIF chưa bật; JPEG grayscale 16-bit/lossless báo unsupported.
- CMYK/YCCK cần kiểm tra bằng bộ JPEG mẫu thực tế.
- Telex/IME và font tiếng Việt trên Windows chưa kiểm chứng; các nút thao tác file trong prototype đang disabled có chủ đích.

## Nhật ký session

| Session | Ngày | Việc đã làm |
|---|---|---|
| 1–4 | 2026-12-22/23 | Tạo repo, tài liệu, workspace, testkit, walk/exact/rank, hash và primitives đầu tiên của M1c. |
| 5 | 2026-12-23 | Gộp prototype giao diện ảo hóa 50.000 dòng vào `main`; CI sau merge xanh Linux/Windows. |
| 6 | 2026-12-23 | Review decoder, sửa CI, thêm JPEG reduced-IDCT, cải thiện cấp phát/budget PNG-TIFF, merge PR #3; CI Linux/Windows xanh. |
