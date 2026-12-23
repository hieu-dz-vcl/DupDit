# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, nhánh review `review/m1c-decoder-review`.

## Đang ở đâu

- **Đã xong trên main: M0, M1a, M1b và prototype M2**: workspace, testkit, duyệt file, nhận diện trùng tuyệt đối, xếp hạng ảnh; prototype egui ảo hóa 50.000 dòng đã gộp qua PR #2.
- **M1c đang được review trong PR #3**: https://github.com/hieu-dz-vcl/DupDit/pull/3. PR vẫn Draft; chưa merge vào `main`.
- Nhánh review hiện tích hợp từ `m1c-decoders`, giữ lại PNG streaming, TIFF strip/tile, EXIF Orientation, alpha, TIFF 16-bit, `MemoryBudget` RAII và `AreaResizer`.
- JPEG đã chuyển sang `jpeg-decoder` reduced-IDCT: chọn 1/2, 1/4 hoặc 1/8 theo cạnh ngắn; nếu cạnh ngắn dưới 256 px thì giữ nguyên độ phân giải. Có test kiểm tra kích thước DCT đầu ra, JPEG lớn và EXIF Orientation.
- PNG không xen kẽ đọc theo dòng; Adam7 cần buffer toàn khung. TIFF đọc từng strip/tile; TIFF một strip vẫn phải giữ cả strip. WebP/BMP hiện giải mã toàn khung qua crate `image`.
- Buffer lớn được xin `MemoryBudget` trước khi cấp phát; helper cấp phát trả lỗi thay vì panic. Chốt an toàn hiện tại là 2 GiB cho một buffer lớn, không phải giới hạn pixel chung.
- CI đã xác nhận Windows test/build/artifact xanh ở một commit review trước đó; các commit mới nhất vẫn đang chờ CI Linux/Windows. Không được coi PR đã xanh cho đến khi CI của head mới nhất hoàn tất.

## Việc tiếp theo

1. Chờ CI trên head mới nhất của PR #3; sửa toàn bộ lỗi fmt/Clippy/test nếu có.
2. Đo RAM và thời gian trên ảnh lớn, đặc biệt ảnh 172 triệu pixel; kiểm tra JPEG progressive/CMYK/YCCK, PNG Adam7, TIFF strip lớn, WebP và BMP.
3. Đánh giá giới hạn 2 GiB và các đường giải mã còn dùng buffer toàn khung; không xóa giới hạn an toàn khi chưa có chiến lược thay thế.
4. Xử lý hoặc ghi rõ backlog: TIFF planar-separated chưa hỗ trợ; AVIF chưa bật; JPEG grayscale 16-bit/lossless chưa hỗ trợ.
5. Chỉ khi M1c đạt tiêu chí mới merge PR #3 vào `main`; sau đó tiếp tục M1d SQLite cache.

## Việc cần người dùng

- **Hiện tại chưa cần thao tác gì.** Agent có thể tiếp tục sửa và chạy CI trên nhánh review.
- Khi cần thử UI/IME trên Windows, sẽ có yêu cầu cụ thể kèm artifact và commit tương ứng. Không cần người dùng kiểm tra code chưa qua CI.

## Cách chạy và kiểm tra

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p dupdit-app
```

## Môi trường và giới hạn

- Workspace dùng Rust stable và eframe 0.38.1, backend glow.
- Cloud không thể mở cửa sổ GUI. Telex/IME, font tiếng Việt và hiệu năng UI thực tế phải được người dùng thử trên Windows.
- Không dùng dữ liệu thật hoặc đường dẫn riêng tư trong test/commit.
- Quét phải chỉ đọc; test thao tác phá hủy chỉ được chạy trong thư mục tạm do test tạo.

## Vấn đề còn treo

- M1c chưa hoàn tất nghiệm thu trên ảnh thật cỡ 172 MP và chưa có benchmark RAM/thời gian.
- PNG Adam7, TIFF một strip lớn, WebP và BMP còn đường giải mã cần buffer tăng theo kích thước ảnh/chunk.
- Một buffer đơn lớn hơn 2 GiB bị từ chối để tránh cấp phát không kiểm soát.
- TIFF planar-separated chưa hỗ trợ; AVIF chưa bật; JPEG grayscale 16-bit/lossless báo unsupported.
- CMYK/YCCK cần kiểm tra bằng bộ JPEG mẫu thực tế.
- Telex/IME và font tiếng Việt trên Windows chưa kiểm chứng; các nút thao tác file trong prototype đang disabled có chủ đích.

## Nhật ký session

| Session | Ngày | Việc đã làm |
|---|---|---|
| 1–4 | 2026-12-22/23 | Tạo repo, tài liệu, workspace, testkit, walk/exact/rank, hash và primitives đầu tiên của M1c. |
| 5 | 2026-12-23 | Gộp prototype giao diện ảo hóa 50.000 dòng vào `main`; sửa API egui 0.38, bỏ ô lọc chưa hoạt động; CI sau merge xanh Linux/Windows. |
| 6 | 2026-12-23 | Tạo PR #3 Draft; sửa Clippy và fixture Windows; thêm JPEG reduced-IDCT, kiểm tra chọn scale theo cạnh ngắn; cải thiện cấp phát và ngân sách buffer PNG/TIFF; cập nhật roadmap/architecture. CI của head mới nhất đang chờ. |
