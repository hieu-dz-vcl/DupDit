# Trạng thái dự án

> **Định hướng ADR-020:** Một pipeline duy nhất: decode + normalize → pHash tìm ứng viên → SSIM xác minh → gom nhóm trực tiếp theo ảnh chuẩn, không ghép bắc cầu. Mục tiêu là các phiên bản của cùng ảnh sau nén, resize/giảm độ phân giải hoặc đổi định dạng; không mở rộng sang ảnh chỉnh sửa nội dung.

Cập nhật: 2026-12-30. Main đang ở commit `816981e` (PR #69); CI main run #902 đã xanh trên Linux và Windows.

## Đang có trên main

- **Core matching:** pHash 64-bit, vét cạn XOR/popcount để tìm ứng viên, cổng tỷ lệ khung hình, SSIM xác minh và gom nhóm theo ảnh chuẩn. Ngưỡng vẫn là provisional.
- **Desktop scan:** GUI worker dùng pipeline trên; có hủy hợp tác, tiến độ theo giai đoạn và cache SQLite cho normalized luma. Cache nằm cạnh executable (`cache.db`); dữ liệu cache được tái sử dụng khi path, size và mtime không đổi.
- **Kết quả:** nhóm được gửi lên UI sau khi matcher hoàn tất; chưa có live streaming nhóm trong lúc matching.
- **File actions:** Copy, Move, chuyển vào Thùng rác và xóa vĩnh viễn; có hộp xác nhận. Mỗi thao tác kiểm tra file còn là regular file và size/mtime khớp snapshot; lỗi từng file được báo riêng. Collision tên đích được xử lý bằng hậu tố.
- **CLI:** `dupdit scan` dùng pHash + SSIM và có `--csv`; CSV tạo mới, không ghi đè file có sẵn. `exact` và benchmark cũ là tiện ích di sản, không phải pipeline sản phẩm.
- **Windows app:** chọn nhiều thư mục, kéo-thả thư mục, Segoe UI nếu đọc được font hệ thống, danh sách nhóm ảo hóa theo chiều dọc.

## Chưa nghiệm thu

1. **Matching thực tế:** chưa có số đo đủ tin cậy trên corpus ảnh thật đã gán nhãn; chưa chốt pHash radius/SSIM threshold. Cần positive variants và hard negatives, chia train/held-out theo ảnh nguồn.
2. **Windows thủ công:** Telex/IME, font tiếng Việt, cuộn danh sách lớn, kéo-thả nhiều thư mục, Copy/Move/Trash/Delete và hộp xác nhận cần thử trên Windows thật. Dùng thư mục tạm riêng cho thao tác ghi.
3. **Decoder/RAM:** còn backlog được ghi trong ROADMAP/SPEC, gồm TIFF planar-separated, AVIF, JPEG grayscale 16-bit/lossless và đo RAM trên các đường giải mã lớn.
4. **UX:** chưa có live result streaming; các nhóm chỉ xuất hiện sau khi matching hoàn tất.
5. **Release/user acceptance:** CI tạo artifact Windows; thao tác và trải nghiệm thực tế chưa được xác nhận bởi người dùng trên máy Windows.

## Kiểm tra tự động gần nhất

- Main commit: `816981eb778379627c43e9e3cd9449af320cc4e9`.
- GitHub Actions CI run #902: completed / success.
- Không thực hiện build hoặc test local trong lần cập nhật tài liệu này.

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
