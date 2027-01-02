# Trạng thái dự án

> **Định hướng ADR-020:** Một pipeline duy nhất: decode + normalize → pHash tìm ứng viên → SSIM xác minh → gom nhóm trực tiếp theo ảnh chuẩn, không ghép bắc cầu. Mục tiêu là các phiên bản của cùng ảnh sau nén, resize/giảm độ phân giải hoặc đổi định dạng; không mở rộng sang ảnh chỉnh sửa nội dung.

Cập nhật: 2026-12-31. `main` hiện ở `c581ebd`; nhánh `fix/daily-review-2026-12-31` ở `13e2080`. Các thay đổi review tổng hợp chưa có trên `main`; branch `feat/m1ef-bench-tests-docs` được tách từ nhánh review đó.

## Baseline được ghi nhận trên nhánh review (không đồng nghĩa đã có trên main)

- **Core matching:** pHash 64-bit, vét cạn XOR/popcount để tìm ứng viên, cổng tỷ lệ khung hình, SSIM xác minh và gom nhóm theo ảnh chuẩn. Ngưỡng vẫn là provisional.
- **Desktop scan:** GUI worker dùng pipeline trên; có hủy hợp tác, tiến độ theo giai đoạn và cache SQLite cho normalized luma. Cache nằm cạnh executable (`cache.db`); dữ liệu cache được tái sử dụng khi path, size và mtime không đổi.
- **Kết quả:** nhóm được gửi lên UI sau khi matcher hoàn tất; chưa có live streaming nhóm trong lúc matching.
- **File actions:** Copy, Move và xóa vĩnh viễn; có hộp xác nhận. **Thùng rác trên Windows đã có code nhưng đang khóa** (`supports_trash()` = false), `trash_verified` từ chối và GUI khóa nút xác nhận. `reveal`/`open` đã có code nhưng chưa có nút trên GUI. Mỗi thao tác kiểm tra file còn là regular file và size/mtime khớp snapshot; lỗi từng file được báo riêng. Collision tên đích được xử lý bằng hậu tố.
- **CLI:** `dupdit scan` dùng pHash + SSIM và có `--csv`; CSV tạo mới, không ghi đè file có sẵn. `exact` và benchmark cũ là tiện ích di sản, không phải pipeline sản phẩm.
- **Windows app:** chọn nhiều thư mục, kéo-thả thư mục, Segoe UI nếu đọc được font hệ thống, danh sách nhóm ảo hóa theo chiều dọc.

## Review tích hợp 2026-12-31 (branch `fix/final-integration-review`, chưa vào main)

- Gộp `fix/app-ui-review-2026-12-31` và `feat/matching-benchmark-harness`; có lệnh `dupdit bench-match`.
- Sửa: Copy/Move giữ tên đích bằng file mới tạo (không ghi xuyên symlink hỏng); Move vào chính thư mục nguồn bị từ chối; snapshot ngày sửa lấy từ lúc duyệt; nhóm mất ảnh chuẩn được đánh dấu quét lại; hủy quét có tác dụng khi đang duyệt và gom file giống hệt; harness từ chối file sản phẩm không quét và hai ID cùng một file.
- Còn lại: Thùng rác/reveal/open trên Windows (M4); ảnh tỷ lệ cạnh quá dài (cạnh ngắn của ảnh SSIM < 11 px) không bao giờ khớp; chưa thử tay trên Windows.

## Review tổng hợp 2026-12-31 (branch `fix/daily-review-2026-12-31`, chưa vào main)

- Gộp `fix/final-integration-review`, `feat/m4-windows-platform` và `feat/hard-negatives-and-docs`.
- Sửa `windows.rs`: bỏ tiền tố `\\?\` trước khi gọi shell API (`SHFileOperationW` không nhận tiền tố này, mà mọi file quét được đều có); thêm `FOF_WANTNUKEWARNING` và chỉ nhận ổ cố định để không xóa vĩnh viễn âm thầm; khởi tạo COM cho `reveal`/`open`.
- Sửa `file_ops`: `trash_verified` từ chối khi `supports_trash()` = false; Copy/Move khác ổ kiểm lại snapshot sau khi chép.
- CI Windows chạy thêm clippy và một phép thử Thùng rác trên file tạm của runner.
- Chưa làm: bật Thùng rác (cần thử tay, xem `docs/WINDOWS-UI-CHECKLIST.md`); nút Open in folder / Open in app; giao diện còn hiện tiền tố `\\?\`.
- Giới hạn đã đo trên ảnh tổng hợp: bản đổi màu (hoán vị kênh RGB) vẫn bị gom với ảnh gốc (pHash 0, SSIM 0,9997) vì so khớp chỉ dùng ảnh xám. Cần người dùng quyết định trước khi đổi.

## Chưa nghiệm thu

1. **Matching thực tế:** chưa có số đo đủ tin cậy trên corpus ảnh thật đã gán nhãn; chưa chốt pHash radius/SSIM threshold. Cần positive variants và hard negatives, chia train/held-out theo ảnh nguồn.
2. **Windows thủ công:** Telex/IME, font tiếng Việt, cuộn danh sách lớn, kéo-thả nhiều thư mục, Copy/Move/Trash/Delete và hộp xác nhận cần thử trên Windows thật. Dùng thư mục tạm riêng cho thao tác ghi.
3. **Decoder/RAM:** còn backlog được ghi trong ROADMAP/SPEC, gồm TIFF planar-separated, AVIF, JPEG grayscale 16-bit/lossless và đo RAM trên các đường giải mã lớn.
4. **UX:** chưa có live result streaming; các nhóm chỉ xuất hiện sau khi matching hoàn tất.
5. **Release/user acceptance:** CI tạo artifact Windows; thao tác và trải nghiệm thực tế chưa được xác nhận bởi người dùng trên máy Windows.

## Kiểm tra tự động gần nhất

- `main`: `c581ebdca3aed87e8a40e9fb10eb4899254935c5`.
- Nhánh review làm base: `fix/daily-review-2026-12-31` @ `13e2080c068ed2d9fc89058bdf83fc3b957aec30`.
- Không có kết quả Cargo local cho thay đổi M1e/M1f trong session này; không suy diễn trạng thái CI.

## Lệnh kiểm tra

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p dupdit-app
```

## Việc tiếp theo

1. Chạy harness benchmark trên dataset private đã gán nhãn; báo candidate recall, final recall, hard-negative FPR, candidate volume, runtime và peak memory.
2. Hoàn tất checklist Windows: `docs/WINDOWS-UI-CHECKLIST.md`.
3. Hoàn tất nghiệm thu decoder/RAM và rà các mục backlog.
4. Sau khi benchmark và acceptance đủ tốt, mới cân nhắc gỡ code legacy; không tạo thêm pipeline matching.

## Cập nhật nhánh `feat/m1ef-bench-tests-docs` (2026-12-31)

- Thêm fixture positive cùng nguồn qua resize + JPEG recompression và sáu cặp hard-negative tổng hợp dùng chung bố cục/palette/texture; thêm test khẳng định positive variants vào cùng nhóm và negative không bị ghép.
- Checklist Windows đã rút gọn, gồm Telex/IME, tên file có dấu, kéo-thả nhiều thư mục, hủy quét, Recycle Bin, Open in folder và Open in app.
- Protocol benchmark bổ sung bảng held-out với candidate recall, final recall, hard-negative FPR, candidate volume, thời gian và peak RSS. Các stage time chưa có instrument trong harness phải ghi `NOT MEASURED`.
- M1f chưa hoàn tất: `dupdit bench` hiện còn đo exact/dHash legacy thay vì pipeline pHash → SSIM. Không công bố số benchmark ADR-020 từ lệnh hiện tại.
- Chưa chạy `cargo fmt`, `cargo clippy` hoặc `cargo test` trong môi trường này.

## Sửa lỗi 2027-01-02 (nhánh `fix/bug-sweep-2027-01-02`, chưa vào main)

- Đã sửa: ảnh còn tick sau khi nhóm biến mất; Move khác ổ lỗi để lại bản sao; cảnh báo `skipped.txt` bị ghi đè; cảnh báo khi xóa hết mọi bản trong nhóm.
- Đã sửa: JPEG CMYK bị giải mã thành âm bản (`HASH_VERSION` = 2, cache cũ tự bỏ); thư mục chọn nằm trong `temp`/`cache` bị bỏ qua khi chọn kèm thư mục cha; đường dẫn hiện tiền tố `\\?\`; `scan --csv` báo lỗi sau khi quét xong; dòng kết quả cao hơn danh sách ảo tính (cuộn lệch); đường dẫn dán kèm ngoặc kép bị từ chối.
- Cần thử trên Windows: dán đường dẫn bằng Copy as path; thẻ ảnh không còn `\\?\`; tên dài bị cắt, rê chuột thấy đủ; cuộn danh sách nhiều nhóm.
- Chưa làm: TIFF CMYK và TIFF bảng màu chưa giải mã được (bị ghi vào `skipped.txt`); thẻ ảnh chưa hiện độ phân giải, EXIF, ngày như SPEC yêu cầu.
