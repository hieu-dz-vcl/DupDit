# Trạng thái dự án

> **Định hướng ADR-020:** Một pipeline duy nhất: decode + normalize → pHash tìm ứng viên → SSIM xác minh → gom nhóm trực tiếp theo ảnh chuẩn, không ghép bắc cầu. Phạm vi là các phiên bản cùng ảnh sau nén, resize/giảm độ phân giải hoặc đổi định dạng; không mở rộng sang ảnh chỉnh sửa nội dung.

Cập nhật: 2026-12-31. Main tại `c581ebdca3aed87e8a40e9fb10eb4899254935c5`. PR #70 và #71 đã merge; commit #71 cập nhật tài liệu và hộp xác nhận dung lượng, sau đó ba commit `dc86691`, `646ef84`, `c581ebd` xóa lần lượt `00_QUY_TAC.md`, `01_CONG_VIEC.md`, `02_BAN_GIAO.md`. CI cho main run #936 đang chạy khi kiểm tra; PR #71 run #910 đã xanh Linux và Windows.

## Đang có trên main

- **Core matching:** pHash 64-bit + vét cạn XOR/popcount tìm ứng viên, cổng tỷ lệ khung hình, SSIM xác minh; gom nhóm trực tiếp theo ảnh chuẩn. Ngưỡng vẫn provisional.
- **Desktop scan:** GUI worker dùng pipeline trên, có hủy hợp tác và tiến độ theo giai đoạn. Nhóm kết quả được gửi lên UI sau khi matching hoàn tất, chưa stream từng nhóm trong lúc quét.
- **Cache:** SQLite lưu normalized luma; `cache.db` nằm cạnh executable. Cache được dùng lại khi path, size và mtime không đổi; cache là dữ liệu phụ, có thể tạo lại.
- **File actions:** Copy, Move và xóa vĩnh viễn có xác nhận. Trước mỗi thao tác, file phải còn là regular file và size/mtime phải khớp snapshot; lỗi từng file được báo riêng. Tên đích trùng được thêm hậu tố, không ghi đè. **Recycle Bin/Trash chưa được triển khai trên Windows**: `WindowsPlatform::trash` trả Unsupported; không fallback sang xóa vĩnh viễn.
- **CLI:** `dupdit scan` chạy pHash + SSIM, hỗ trợ `--csv`; CSV được tạo mới, không ghi đè file có sẵn. `exact` và benchmark cũ là tiện ích legacy, không phải pipeline matching sản phẩm.
- **GUI:** chọn nhiều thư mục, kéo-thả thư mục, danh sách nhóm ảo hóa theo chiều dọc. Hộp xác nhận Copy/Move/Delete hiển thị số file và tổng dung lượng đã chọn.
- **Windows:** cache path và file-operation guards đã được nối vào app; Telex/IME, font tiếng Việt và hiệu năng danh sách lớn vẫn cần người dùng xác nhận trên Windows 10/11.

## Chưa nghiệm thu

1. **Matching thực tế:** chưa có corpus ảnh thật đã gán nhãn và số đo đủ tin cậy; chưa chốt pHash radius/SSIM threshold. Cần positive variants và hard negatives, chia held-out theo ảnh nguồn.
2. **Windows thủ công:** Telex/IME, font, cuộn ≥50.000 nhóm, kéo-thả nhiều thư mục, Copy/Move/xóa vĩnh viễn và hành vi Trash unsupported cần test trên Windows thật. Chỉ dùng thư mục tạm.
3. **Recycle Bin:** chưa hỗ trợ trên main. Không đánh dấu Trash đạt; không dùng Delete mặc định như thao tác xóa an toàn cho tới khi có implementation Windows.
4. **Decoder/RAM:** còn backlog trong ROADMAP/SPEC: TIFF planar-separated, AVIF, JPEG grayscale 16-bit/lossless và đo RAM trên các đường giải mã lớn.
5. **UX:** chưa có live result streaming; nhóm chỉ xuất hiện sau khi matcher hoàn tất.
6. **Release/user acceptance:** CI build Windows thành công không thay thế việc mở app và thử thao tác thực tế trên Windows.

## Nhánh đang chờ PR

Các nhánh dưới đây chưa có PR mở tại thời điểm kiểm tra:

| Branch | Ahead so với main | CI push gần nhất | Nội dung chính |
|---|---:|---|---|
| `feat/matching-benchmark-harness` | 9 | #928 success | CLI `bench-match` và protocol benchmark |
| `fix/final-integration-review` | 17 | #934 success (cả #929/#930 cũng success) | Tích hợp benchmark, sửa file actions/worker/matching và checklist |
| `feat/hard-negatives-and-docs` | 20 | #933 success | Gồm tích hợp trên, thêm synthetic hard-negative suite và cập nhật docs |
| `fix/app-ui-review-2026-12-31` | 2 | #927 failure | Guard UI state, dedupe bytes, giảm clone theo frame |
| `feat/m4-windows-platform` | 18 | #935 failure | Windows Trash/Reveal/Open/long-path implementation; có chồng lấn với integration/benchmark |

Ba nhánh xanh có nội dung chồng lấn đáng kể: `fix/final-integration-review` đã chứa benchmark harness; `feat/hard-negatives-and-docs` chứa cả phần benchmark và integration. Không merge cả ba như ba PR độc lập mà chưa chọn thứ tự/tách diff; xem các bản nháp PR và rủi ro trong báo cáo bàn giao. Hai nhánh đỏ không được coi là sẵn sàng merge.

## Kiểm tra tự động

- Main HEAD: `c581ebdca3aed87e8a40e9fb10eb4899254935c5`.
- CI main run #936: in progress tại thời điểm kiểm tra; không ghi nhận là pass.
- PR #71 CI run #910: success trên Linux và Windows.
- Không chạy build/test local trong lần cập nhật tài liệu này.

## Lệnh kiểm tra

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p dupdit-app
```

## Việc tiếp theo

1. Chọn một nhánh tích hợp làm PR chính; xử lý phần trùng lặp giữa benchmark, integration và hard negatives trước khi merge.
2. Chạy harness benchmark trên dataset private đã gán nhãn; báo candidate recall, final recall, hard-negative FPR, candidate volume, runtime và peak memory.
3. Hoàn tất checklist Windows, đặc biệt IME/font, ≥50.000 nhóm, Copy/Move/permanent Delete và xác nhận Trash hiện unsupported.
4. Hoàn tất nghiệm thu decoder/RAM và rà backlog.
5. Chỉ gỡ code legacy sau khi pipeline duy nhất có benchmark và regression coverage đủ tốt.
