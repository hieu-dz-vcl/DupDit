# Trạng thái dự án

> **Định hướng ADR-020/022:** Tìm các phiên bản tái mã hóa của cùng ảnh nguồn (ví dụ upload/download mạng xã hội, nén, resize, đổi định dạng), sau đó đánh giá bản nào giữ chất lượng tốt hơn. Matching và quality ranking là hai nhiệm vụ riêng. Không dùng độ phân giải/dung lượng đơn lẻ làm kết luận chất lượng; công thức ranking chưa được chốt.

Cập nhật: 2027-01-02. `main` hiện ở `071f069` (đã bao gồm PR #73 `fix/daily-review-2026-12-31` và PR #72 `feat/m1ef-bench-tests-docs`).

## Định hướng sản phẩm mới (ADR-022, 2027-01-02)

- Kịch bản cốt lõi: người dùng chụp ảnh, upload lên mạng xã hội rồi tải về máy tính; bản tải về có thể bị nén, resize/giảm độ phân giải hoặc đổi định dạng.
- DupDit phải tìm các phiên bản của **cùng ảnh nguồn**, không phải ảnh chỉ na ná nhau và không cần byte-identical matching.
- Sau matching mới đánh giá chất lượng từng phiên bản. Độ phân giải/dung lượng cao hơn không mặc định đồng nghĩa chất lượng tốt hơn.
- Quality scoring chưa có implementation và chưa chốt công thức. Cần benchmark trên cặp cùng nguồn có thứ tự chất lượng được xác nhận; khi không chắc chắn phải để người dùng quyết định.
- Không tự động xóa. Các quy tắc read-only và xác nhận thao tác file vẫn giữ nguyên.
- Photodedupe là đối tượng nghiên cứu trực tiếp đầu tiên; Czkawka/Krokiet, DupeGem và imagededup là nguồn tham khảo kỹ thuật/benchmark. Chưa có head-to-head benchmark nên không kết luận dự án nào tốt hơn.

## Hiện trạng trên main

- **Core matching:** pHash 64-bit, vét cạn XOR/popcount để tìm ứng viên, cổng tỷ lệ khung hình, SSIM xác minh và gom nhóm theo ảnh chuẩn. Ngưỡng vẫn là provisional.
- **Desktop scan:** GUI worker dùng pipeline trên; có hủy hợp tác, tiến độ theo giai đoạn và cache SQLite cho normalized luma. Cache nằm cạnh executable (`cache.db`); dữ liệu cache được tái sử dụng khi path, size và mtime không đổi.
- **Kết quả:** nhóm được gửi lên UI sau khi matcher hoàn tất; chưa có live streaming nhóm trong lúc matching.
- **File actions:** Copy, Move và xóa vĩnh viễn; có hộp xác nhận. **Thùng rác trên Windows đã có code nhưng đang khóa** (`supports_trash()` = false), `trash_verified` từ chối và GUI khóa nút xác nhận. `reveal`/`open` đã có code nhưng chưa có nút trên GUI. Mỗi thao tác kiểm tra file còn là regular file và size/mtime khớp snapshot; lỗi từng file được báo riêng. Collision tên đích được xử lý bằng hậu tố.
- **CLI:** `dupdit scan` dùng pHash + SSIM và có `--csv`; CSV tạo mới, không ghi đè file có sẵn. `exact` và benchmark cũ là tiện ích di sản, không phải pipeline sản phẩm.
- **Windows app:** chọn nhiều thư mục, kéo-thả thư mục, Segoe UI nếu đọc được font hệ thống, danh sách nhóm ảo hóa theo chiều dọc.

## Tích hợp và sửa lỗi đã có trên main

- Gộp `fix/app-ui-review-2026-12-31` và `feat/matching-benchmark-harness`; có lệnh `dupdit bench-match`.
- Sửa: Copy/Move giữ tên đích bằng file mới tạo (không ghi xuyên symlink hỏng); Move vào chính thư mục nguồn bị từ chối; snapshot ngày sửa lấy từ lúc duyệt; nhóm mất ảnh chuẩn được đánh dấu quét lại; hủy quét có tác dụng khi đang duyệt và gom file giống hệt; harness từ chối file sản phẩm không quét và hai ID cùng một file.
- Còn lại: Thùng rác/reveal/open trên Windows (M4); ảnh tỷ lệ cạnh quá dài (cạnh ngắn của ảnh SSIM < 11 px) không bao giờ khớp; chưa thử tay trên Windows.

## Daily review đã merge qua PR #73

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

- `main`: `071f069fa1dc2d20c342d5babc4e97e99f9b6429`; PR #72 và #73 đã có trong lịch sử nhánh.
- Không có kết quả Cargo local cho thay đổi M1e/M1f trong session này; không suy diễn trạng thái CI.

## Lệnh kiểm tra

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p dupdit-app
```

## Quyết định sản phẩm đang chờ chủ repo

1. Ảnh đổi màu (hoán vị kênh RGB) hiện có thể bị gom cùng ảnh gốc do SSIM chỉ xác minh ảnh xám; cần chốt có đổi hành vi hay không.
2. Chỉ bật `supports_trash() = true` sau khi chạy tay `docs/WINDOWS-UI-CHECKLIST.md` trên Windows 10/11.
3. Chốt có hỗ trợ AVIF trên CI Windows hay không.
4. Chốt khôi phục hay bỏ hẳn `00_QUY_TAC.md`, `01_CONG_VIEC.md`, `02_BAN_GIAO.md` trên `main`.

## Việc tiếp theo

1. Nghiên cứu code và workflow Photodedupe; ghi rõ thuật toán, cách chọn bản, giới hạn và license. Chưa sao chép code hoặc thay pipeline.
2. Hoàn thiện benchmark matching trên dataset private có positive pairs mô phỏng upload/download mạng xã hội và hard negatives; báo candidate recall, final recall, hard-negative FPR, candidate volume, runtime và peak memory.
3. Thiết kế bộ cặp cùng ảnh nguồn có thứ tự chất lượng được xác nhận; nghiên cứu quality signals và đo pairwise/top-1 ranking accuracy. Chưa triển khai quality score trước khi có protocol và dữ liệu.
4. Hoàn tất checklist Windows: `docs/WINDOWS-UI-CHECKLIST.md`.
5. Hoàn tất nghiệm thu decoder/RAM và rà backlog. Chỉ sau benchmark/acceptance mới cân nhắc dọn code legacy; không tạo thêm pipeline matching.

## Benchmark tests và docs đã merge qua PR #72

- Thêm fixture positive cùng nguồn qua resize + JPEG recompression và sáu cặp hard-negative tổng hợp dùng chung bố cục/palette/texture; thêm test khẳng định positive variants vào cùng nhóm và negative không bị ghép.
- Checklist Windows đã rút gọn, gồm Telex/IME, tên file có dấu, kéo-thả nhiều thư mục, hủy quét, Recycle Bin, Open in folder và Open in app.
- Protocol benchmark bổ sung bảng held-out với candidate recall, final recall, hard-negative FPR, candidate volume, thời gian và peak RSS. Các stage time chưa có instrument trong harness phải ghi `NOT MEASURED`.
- M1f chưa hoàn tất: `dupdit bench` hiện còn đo exact/dHash legacy thay vì pipeline pHash → SSIM. Không công bố số benchmark ADR-020 từ lệnh hiện tại.
- Chưa chạy `cargo fmt`, `cargo clippy` hoặc `cargo test` trong môi trường này.
