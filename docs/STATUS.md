# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, đang triển khai giới hạn ảnh 200 MiB trên nhánh `fix/image-size-limit-200mib`.

## Đang ở đâu

- Quyết định mới: file ảnh tối đa 200 MiB. Nhánh `fix/image-size-limit-200mib` đang triển khai lọc ở bước duyệt, guard tại decoder, log `skipped.txt` và test biên; chưa merge.

- **Đã có trên main: M0, M1a, M1b, cache M1d và prototype M2**: workspace, testkit, duyệt file, nhận diện trùng tuyệt đối, xếp hạng ảnh; prototype egui ảo hóa 50.000 dòng đã gộp qua PR #2.
- **PR #3 đã squash-merge vào main** tại commit `7f3862a966780c3140047349706c57c95ec9fd4a`.
- PR #8 đã merge SQLite cache; PR #7 đã merge test decode/hash và benchmark cô lập tiến trình. CI Linux/Windows xanh trên các head trước khi merge.
- CI của PR #3 xanh trên head `877e9abc`: Linux fmt/Clippy/tests; Windows tests, Release build và upload artifact đều thành công.
- Decoder nền tảng hiện có: JPEG reduced-IDCT 1/2, 1/4, 1/8; PNG đọc theo dòng (Adam7 dùng full-frame fallback); TIFF strips chuyển từng hàng vào resizer, tiles dùng buffer cho một hàng tile; WebP/BMP full-frame.
- Đã giữ lại `MemoryBudget` RAII, `AreaResizer`, EXIF Orientation, alpha, TIFF 16-bit, BigTIFF theo khả năng crate, và testkit.
- Buffer lớn được xin ngân sách trước khi cấp phát; lỗi cấp phát được trả về thay vì panic. Chốt an toàn hiện tại là 2 GiB cho một buffer lớn.
- Artifact Windows `dupdit-app-windows-x64` được tạo từ CI run #51280592985; hết hạn 2027-03-23.

## M1c. Decode/hash và benchmark

- PR #7 đã merge; test hồi quy decode/hash và benchmark tiến trình riêng chạy được trên CI Linux/Windows.
- Benchmark cục bộ với PNG tổng hợp 139 MP đo khoảng 3,4 giây decode, 23 ms hash và 8,6 MiB peak RSS. Sau quyết định giới hạn 200 MiB, đây chỉ là số đo tham khảo, không còn là tiêu chí bắt buộc.
- M1c còn việc đo RAM/thời gian trên các định dạng thực tế có dung lượng ≤200 MiB; không yêu cầu nghiệm thu ảnh 172 MP/ảnh cực lớn.

## M1d. Cache và tiếp tục

- PR #8 đã merge cache SQLite với WAL, ghi theo lô, `hash_version`, dữ liệu skipped và test resume sau dừng đột ngột.

## M2. Khung giao diện

- PR #9 đã merge: Segoe UI trên Windows với fallback egui, `rfd` folder picker, kéo-thả và danh sách thư mục có thể bỏ mục; `Cargo.lock` đã cập nhật.
- CI Linux/Windows xanh. Chưa thử Telex, font và thao tác folder picker trực tiếp trên Windows; checklist: `docs/WINDOWS-UI-CHECKLIST.md`.

## M1e. So khớp và gom nhóm

- PR #10 đã merge matcher BK-tree recall-safe, gom nhóm theo ảnh tham chiếu không bắc cầu và xác nhận `SamePixels`; CI Linux/Windows và test workspace xanh trên head đã merge.
- M1e chưa hoàn tất: còn `GroupStore` gia tăng, property tests, test riêng từng cổng verify và nghiệm thu toàn bộ bảng SPEC.

## M1f. CLI và benchmark bước đầu

- PR #11 đã merge `dupdit exact` và `dupdit bench`; đầu vào được kiểm tra, mục bị bỏ qua có lý do, chỉ đọc nguồn.
- Benchmark hiện đo riêng thời gian duyệt và băm/gom nhóm exact; chưa đo decode/near-match hoặc peak RSS. Đã thử với hai PNG giống nhau trong thư mục tạm và xác nhận nội dung/ngày sửa không đổi.
- M1f chưa hoàn tất: còn Scanner pipeline, lệnh `scan`/CSV, benchmark đủ giai đoạn và test bất biến không ghi.

## Các nhánh sau

- Các nhánh M3, M4, M5, M6 và M7 chỉ có placeholder `.gitkeep`, chưa có thay đổi triển khai để merge.
- Nhánh M1f cũ cũng chỉ là placeholder; phần CLI mới đã được merge qua PR #11.

## Việc tiếp theo

1. Hoàn tất nhánh `fix/image-size-limit-200mib`: CI xanh, xác nhận file >200 MiB không bị exact-hash/decode và được append vào `skipped.txt`; sau đó mở PR để merge.
2. Rà lại backlog M1c theo giới hạn 200 MiB; bỏ yêu cầu nghiệm thu ảnh 172 MP nếu file mẫu vượt giới hạn, chỉ giữ benchmark trong phạm vi dung lượng được hỗ trợ.
3. Hoàn tất M1e: property tests, kiểm tra `GroupStore` gia tăng so với batch, rồi nghiệm thu trên toàn bộ bảng SPEC.
4. Rà các đường còn cần buffer lớn: PNG Adam7, TIFF một strip lớn, WebP/BMP; đánh giá chốt an toàn 2 GiB trong phạm vi file ≤200 MiB.
5. Tiếp tục M1f: Scanner pipeline, `dupdit scan`, CSV và benchmark đủ giai đoạn.
6. Giữ backlog rõ ràng: TIFF planar-separated chưa hỗ trợ; AVIF chưa bật; JPEG grayscale 16-bit/lossless chưa hỗ trợ.

## Việc cần người dùng

- Cần thử UI/IME trên Windows theo `docs/WINDOWS-UI-CHECKLIST.md`: Telex, hiển thị tiếng Việt, cuộn 50.000 dòng, Segoe UI và folder picker/drag-drop.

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

- M1c còn thiếu benchmark RAM/thời gian trên bộ ảnh đại diện ≤200 MiB.
- PNG Adam7, TIFF một strip lớn, WebP và BMP còn đường giải mã có bộ đệm phụ thuộc kích thước ảnh/chunk; chỉ cần tối ưu thêm nếu ảnh ≤200 MiB gây vượt ngân sách RAM hoặc lỗi thực tế.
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
| 7 | 2026-12-23 | Merge PR #8 (SQLite cache), PR #7 (decode/hash benchmark), PR #9 (M2 Windows UI), PR #10 (M1e matcher/group batch) và PR #11 (M1f CLI bước đầu); xác nhận CI Linux/Windows. |
