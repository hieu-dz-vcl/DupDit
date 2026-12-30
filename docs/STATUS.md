# Trạng thái dự án

> **Định hướng mới 2026-12-27:** matching tập trung tìm các phiên bản của cùng ảnh sau upload/download, nén, resize/giảm độ phân giải và chuyển đổi định dạng. Hướng kiến trúc là pHash tìm ứng viên + SSIM xác minh. Không còn yêu cầu tìm file trùng 100% theo byte. Code exact/dHash hiện tại là triển khai cũ, chưa được thay thế; không nhầm trạng thái code với định hướng mới.

Cập nhật lần cuối: 2026-12-30. PR #57 đã đưa core pHash + SSIM lên main; PR #59 đã nối GUI worker vào pipeline. PR #60 đang sửa rustfmt và lỗi test Windows đã phát hiện sau merge; chỉ đánh dấu ổn định sau khi CI head mới xanh.

## Đang ở đâu

- **Đã có trên main: M0, M1a, M1b, cache M1d và M2 prototype**: workspace, testkit, duyệt file, xếp hạng ảnh, egui ảo hóa, chọn/kéo-thả thư mục. GUI worker hiện đã được nối với matcher pHash + SSIM; thao tác file và streaming chưa có.
- PR #59 đã squash-merge GUI matcher integration; PR #60 đang sửa format và lỗi kiểm thử Windows trước khi xem integration là ổn định.
- PR #8 đã merge SQLite cache; PR #7 đã merge test decode/hash và benchmark cô lập tiến trình. CI Linux/Windows xanh trên các head trước khi merge.
- CI của PR #3 xanh trên head `877e9abc`: Linux fmt/Clippy/tests; Windows tests, Release build và upload artifact đều thành công.
- Decoder nền tảng hiện có: JPEG reduced-IDCT 1/2, 1/4, 1/8; PNG đọc theo dòng (Adam7 dùng full-frame fallback); TIFF strips chuyển từng hàng vào resizer, tiles dùng buffer cho một hàng tile; WebP/BMP full-frame.
- Đã giữ lại `MemoryBudget` RAII, `AreaResizer`, EXIF Orientation, alpha, TIFF 16-bit, BigTIFF theo khả năng crate, và testkit.
- Buffer lớn được xin ngân sách trước khi cấp phát; lỗi cấp phát được trả về thay vì panic. Chốt an toàn hiện tại là 2 GiB cho một buffer lớn.
- Artifact Windows `dupdit-app-windows-x64` được tạo từ CI run #51280592985; hết hạn 2027-03-23.

## Core pipeline pHash + SSIM (PR 1, ADR-021)

- Có trong `crates/core`: `normalize` (luma giữ tỷ lệ, resize area), `phash` (64-bit DCT), `ssim` (Gauss 11×11), `version_match::find_version_groups` (exact fast path BLAKE3 → pHash vét cạn → cổng tỷ lệ → SSIM → gom nhóm theo ảnh chuẩn, không bắc cầu, tất định) và `MatchingThresholds` trong `ScanConfig.matching`.
- GUI worker đã gọi `find_version_groups` và hiển thị nhóm theo pHash + SSIM. Kết quả vẫn được công bố theo lô sau khi matcher xử lý xong cả lượt quét; chưa có streaming. `Scanner`, `GroupStore` và CLI vẫn dùng đường dHash cũ. Code cũ chưa được gỡ.
- Mọi ngưỡng là `PROVISIONAL_*`, chưa benchmark. Test hiện có là ảnh tổng hợp, chỉ chứng minh cơ chế (nén JPEG, resize, JPG/PNG/WebP/BMP, alpha, EXIF, bản sao giống hệt, không bắc cầu, tất định, file lỗi/quá lớn/quá nhỏ).
- Giới hạn: ICC bị bỏ qua; SSIM tối đa 256 px cạnh dài; SSIM chạy tuần tự (chưa tối ưu, chờ số đo); pHash/luma chưa được cache SQLite lưu.

## M1c. Decode/hash và benchmark

- PR #7 đã merge; test hồi quy decode/hash và benchmark tiến trình riêng chạy được trên CI Linux/Windows.
- Benchmark cục bộ với PNG tổng hợp 139 MP đo khoảng 3,4 giây decode, 23 ms hash và 8,6 MiB peak RSS. Đây chưa thay thế nghiệm thu ảnh 172 MP hoặc bộ mẫu JPEG progressive/CMYK/YCCK.
- M1c chưa hoàn tất: cần đo peak RSS/thời gian trên ảnh 172 MP và rà các định dạng/đường giải mã còn backlog.

## M1d. Cache và tiếp tục

- PR #8 đã merge cache SQLite với WAL, ghi theo lô, `hash_version`, dữ liệu skipped và test resume sau dừng đột ngột.

## M2. Khung giao diện

- PR #9 đã merge: Segoe UI trên Windows với fallback egui, `rfd` folder picker, kéo-thả và danh sách thư mục có thể bỏ mục; `Cargo.lock` đã cập nhật.
- CI Linux/Windows xanh. Chưa thử Telex, font và thao tác folder picker trực tiếp trên Windows; checklist: `docs/WINDOWS-UI-CHECKLIST.md`.

## M1e. So khớp và gom nhóm

- PR #10 đã merge matcher BK-tree recall-safe, gom nhóm theo ảnh tham chiếu không bắc cầu và xác nhận `SamePixels`; CI Linux/Windows và test workspace xanh trên head đã merge.
- M1e đã hoàn tất phần core: `GroupStore` gia tăng được đối chiếu với batch và test bất biến ngẫu nhiên bảo vệ ảnh chuẩn, thành viên duy nhất và không ghép bắc cầu. Còn nghiệm thu toàn bộ bảng SPEC trên bộ mẫu tích hợp.

## M1f. CLI và benchmark bước đầu

- PR #11 đã merge `dupdit exact` và `dupdit bench`; đầu vào được kiểm tra, mục bị bỏ qua có lý do, chỉ đọc nguồn.
- Benchmark hiện đo riêng thời gian duyệt và băm/gom nhóm exact; chưa đo decode/near-match hoặc peak RSS. Đã thử với hai PNG giống nhau trong thư mục tạm và xác nhận nội dung/ngày sửa không đổi.
- M1f chưa hoàn tất: còn Scanner pipeline, lệnh `scan`/CSV, benchmark đủ giai đoạn và test bất biến không ghi.

## Các nhánh sau

- Các nhánh M3, M4, M5, M6 và M7 chỉ có placeholder `.gitkeep`, chưa có thay đổi triển khai để merge.
- Nhánh M1f cũ cũng chỉ là placeholder; phần CLI mới đã được merge qua PR #11.

## Việc tiếp theo

0. PR 2: harness benchmark đọc dataset ngoài Git (positive pairs + hard negatives, chia theo ảnh nguồn), đo candidate recall, final recall, hard-negative FPR, thời gian và RAM bằng `find_version_groups`, rồi mới chốt `MatchingThresholds`. Sau đó PR 3 (nối Scanner/GroupStore/CLI/GUI, cache pHash) và PR 4 (gỡ dHash/BK-tree/SamePixels cũ).

1. Hoàn tất nghiệm thu M1c bằng benchmark RAM/thời gian trên ảnh 172 MP và bộ mẫu JPEG progressive/CMYK/YCCK.
2. Nghiệm thu M1e trên toàn bộ bảng SPEC và bổ sung case chuỗi không bắc cầu/ảnh khác nội dung nhưng có bố cục tương tự nếu bộ mẫu chưa phủ; property tests (gia tăng == batch, bất biến nhóm) đã có.
3. Rà các đường còn cần buffer lớn: PNG Adam7, TIFF một strip lớn, WebP/BMP; đánh giá chốt an toàn 2 GiB.
4. Tiếp tục M1f: nối `dupdit scan` trực tiếp với `ScanHandle`, đủ tham số CLI/CSV và benchmark các giai đoạn.
5. Giữ backlog rõ ràng: TIFF planar-separated chưa hỗ trợ; AVIF chưa bật; JPEG grayscale 16-bit/lossless chưa hỗ trợ.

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
| 7 | 2026-12-23 | Merge PR #8 (SQLite cache), PR #7 (decode/hash benchmark), PR #9 (M2 Windows UI), PR #10 (M1e matcher/group batch) và PR #11 (M1f CLI bước đầu); xác nhận CI Linux/Windows. |
| 8 | 2026-12-24 | Thêm `Scanner`/`ScanHandle` core với event, tạm dừng/tiếp tục/dừng và test chạy thư mục PNG thực; tick cache, GroupStore và property tests đã có trong ROADMAP. |
| 10 | 2026-12-28 | PR 1: core pipeline pHash + SSIM (`normalize`, `phash`, `ssim`, `version_match`, `MatchingThresholds`) và 17 test tích hợp; ghi ADR-021. |
| 9 | 2026-12-25 | Thêm property test M1e cho bất biến ảnh chuẩn, thành viên duy nhất, so trực tiếp và tương đương incremental/batch; ghi quyết định không cần settle. |
