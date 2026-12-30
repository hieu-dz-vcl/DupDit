# Trạng thái dự án

> **Định hướng mới 2026-12-27:** matching tập trung tìm các phiên bản của cùng ảnh sau upload/download, nén, resize/giảm độ phân giải và chuyển đổi định dạng. Hướng kiến trúc là pHash tìm ứng viên + SSIM xác minh. Không còn yêu cầu tìm file trùng 100% theo byte. Code exact/dHash hiện tại là triển khai cũ, chưa được thay thế; không nhầm trạng thái code với định hướng mới.

Cập nhật lần cuối: 2026-12-30, sau PR #68 (main head `98142c4`). PR #61 thêm workflow phát hành Windows portable; #62 gia cố SSIM/aspect-ratio/scan worker; #63 viết lại README; #64 chuyển `dupdit scan` sang pHash + SSIM; #65 ghi benchmark PNG 139.24 MP đã xác minh từ CI; #66 thêm hủy quét hợp tác và thông báo tiến độ; #67 thêm file_ops core; #68 nối Copy/Move/Delete/Trash vào GUI với hộp xác nhận.

## Đang ở đâu

- **Đã có trên main:** workspace/testkit, duyệt file, cache SQLite, GUI egui ảo hóa, GUI worker và CLI `scan` dùng pipeline pHash + SSIM; GUI có nút hủy quét và trạng thái tiến độ; file_ops core cùng Copy/Move/Delete/Trash đã được nối vào GUI.
- **Còn thiếu:** kết quả nhóm chưa được stream dần trong lúc matching (worker vẫn công bố nhóm sau khi matcher hoàn tất); Scanner/GroupStore và cache chưa được chuyển đồng bộ sang pipeline mới; một số thao tác UI và nghiệm thu Windows còn dang dở.
- PR #8 đã merge SQLite cache; PR #7 đã merge test decode/hash và benchmark cô lập tiến trình. CI Linux/Windows xanh trên các head trước khi merge.
- CI của PR #3 xanh trên head `877e9abc`: Linux fmt/Clippy/tests; Windows tests, Release build và upload artifact đều thành công.
- Decoder nền tảng hiện có: JPEG reduced-IDCT 1/2, 1/4, 1/8; PNG đọc theo dòng (Adam7 dùng full-frame fallback); TIFF strips chuyển từng hàng vào resizer, tiles dùng buffer cho một hàng tile; WebP/BMP full-frame.
- Đã giữ lại `MemoryBudget` RAII, `AreaResizer`, EXIF Orientation, alpha, TIFF 16-bit, BigTIFF theo khả năng crate, và testkit.
- Buffer lớn được xin ngân sách trước khi cấp phát; lỗi cấp phát được trả về thay vì panic. Chốt an toàn hiện tại là 2 GiB cho một buffer lớn.
- Artifact Windows `dupdit-app-windows-x64` được tạo từ CI run #51280592985; hết hạn 2027-03-23.

## Core pipeline pHash + SSIM (PR 1, ADR-021)

- Có trong `crates/core`: `normalize` (luma giữ tỷ lệ, resize area), `phash` (64-bit DCT), `ssim` (Gauss 11×11), `version_match::find_version_groups` (exact fast path BLAKE3 → pHash vét cạn → cổng tỷ lệ → SSIM → gom nhóm theo ảnh chuẩn, không bắc cầu, tất định) và `MatchingThresholds` trong `ScanConfig.matching`.
- GUI worker (PR #59) và CLI `dupdit scan` (PR #64) hiện gọi `find_version_groups` theo pHash + SSIM. CLI tiếp tục chỉ đọc nguồn và tạo CSV bằng `create_new`. GUI vẫn nhận kết quả nhóm sau khi matcher xử lý xong cả lượt quét; PR #66 mới bổ sung hủy hợp tác và thông báo tiến độ tạo preview, chưa phải streaming nhóm kết quả. `Scanner`/`GroupStore` cũ và code dHash/BK-tree/SamePixels vẫn còn; chưa có cache pHash/luma.
- Mọi ngưỡng là `PROVISIONAL_*`, chưa benchmark. Test hiện có là ảnh tổng hợp, chỉ chứng minh cơ chế (nén JPEG, resize, JPG/PNG/WebP/BMP, alpha, EXIF, bản sao giống hệt, không bắc cầu, tất định, file lỗi/quá lớn/quá nhỏ).
- Giới hạn: ICC bị bỏ qua; SSIM tối đa 256 px cạnh dài; SSIM chạy tuần tự (chưa tối ưu, chờ số đo); pHash/luma chưa được cache SQLite lưu.

## M1c. Decode/hash và benchmark

- PR #7 đã merge; test hồi quy decode/hash và benchmark tiến trình riêng chạy được trên CI Linux/Windows.
- PR #65 ghi số đo đã xác minh từ CI run #862 trên PNG tổng hợp 11.800×11.800 (139,24 MP): tạo fixture 5.785 ms, decode 3.291 ms, hash 22 ms, peak RSS 10.584 KiB (~10,3 MiB), MemoryBudget 256 MiB. Đây là một lượt đo trên Linux CI runner, không phải median/p95.
- M1c chưa hoàn tất: chưa đo ảnh 172 MP, JPEG progressive/CMYK/YCCK, PNG Adam7, TIFF một strip lớn và peak RSS WebP/BMP; các giới hạn này vẫn nằm trong `docs/BENCH.md`.

## M1d. Cache và tiếp tục

- PR #8 đã merge cache SQLite với WAL, ghi theo lô, `hash_version`, dữ liệu skipped và test resume sau dừng đột ngột.

## M2. Khung giao diện

- PR #9 đã merge: Segoe UI trên Windows với fallback egui, `rfd` folder picker, kéo-thả và danh sách thư mục có thể bỏ mục; `Cargo.lock` đã cập nhật.
- CI Linux/Windows xanh. Chưa thử Telex, font và thao tác folder picker trực tiếp trên Windows; checklist: `docs/WINDOWS-UI-CHECKLIST.md`.

## M1e. So khớp và gom nhóm

- PR #10 đã merge matcher BK-tree recall-safe, gom nhóm theo ảnh tham chiếu không bắc cầu và xác nhận `SamePixels`; CI Linux/Windows và test workspace xanh trên head đã merge.
- M1e đã hoàn tất phần core: `GroupStore` gia tăng được đối chiếu với batch và test bất biến ngẫu nhiên bảo vệ ảnh chuẩn, thành viên duy nhất và không ghép bắc cầu. Còn nghiệm thu toàn bộ bảng SPEC trên bộ mẫu tích hợp.

## M1f. CLI và benchmark bước đầu

- PR #64 chuyển `dupdit scan` từ dHash/exact sang `find_version_groups` (pHash + SSIM), in số liệu candidate/SSIM và nhóm phiên bản, hỗ trợ CSV với `create_new`; test xác nhận scan không sửa file nguồn và CSV có nhóm phiên bản.
- CLI `scan` đã thống nhất thuật toán với GUI; `dupdit bench` vẫn chưa đo riêng đủ các giai đoạn decode/hash/matching hoặc peak RSS cho matching.
- M1f còn việc nối Scanner/ScanHandle và cache vào pipeline mới, bổ sung protocol benchmark matching trên dataset có positive pairs/hard negatives.

## Các nhánh sau

- M3 đã có hủy quét hợp tác và status tiến độ (#66), nhưng chưa stream nhóm kết quả vào GUI.
- M4 đã có file_ops core và GUI Copy/Move/Delete/Trash (#67–#68); vẫn thiếu Open in folder/app và nghiệm thu thao tác thực tế trên Windows.
- M6 đã có workflow release theo tag và README hướng dẫn (#61, #63); chưa xác nhận một lần phát hành thực tế bằng tag.
- M5 và M7 vẫn là phần việc chưa triển khai/ nghiệm thu; các mục chi tiết tiếp tục theo ROADMAP.

## Việc tiếp theo

0. Hoàn thiện harness benchmark dataset ngoài Git (positive pairs + hard negatives, chia theo ảnh nguồn), đo candidate recall, final recall, hard-negative FPR, candidate volume, thời gian và RAM bằng `find_version_groups`; chỉ chốt `MatchingThresholds` sau held-out evaluation. Sau đó chuyển Scanner/GroupStore và cache sang pipeline pHash + SSIM, rồi mới gỡ dHash/BK-tree/SamePixels cũ.

1. Hoàn tất nghiệm thu M1c bằng benchmark RAM/thời gian trên ảnh 172 MP và bộ mẫu JPEG progressive/CMYK/YCCK.
2. Nghiệm thu M1e trên toàn bộ bảng SPEC và bổ sung case chuỗi không bắc cầu/ảnh khác nội dung nhưng có bố cục tương tự nếu bộ mẫu chưa phủ; property tests (gia tăng == batch, bất biến nhóm) đã có.
3. Rà các đường còn cần buffer lớn: PNG Adam7, TIFF một strip lớn, WebP/BMP; đánh giá chốt an toàn 2 GiB.
4. Nối Scanner/GroupStore/ScanHandle và cache vào pipeline pHash + SSIM; giữ CLI `scan` hiện đã chuyển qua `find_version_groups`. Hoàn thiện benchmark tách các giai đoạn.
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

- M1c mới có một phép đo CI trên PNG tổng hợp 139,24 MP; chưa nghiệm thu ảnh 172 MP và các định dạng/đường giải mã còn backlog.
- PNG Adam7, TIFF một strip lớn, WebP và BMP còn đường giải mã có bộ đệm phụ thuộc kích thước ảnh/chunk.
- Một buffer đơn lớn hơn 2 GiB bị từ chối để tránh cấp phát không kiểm soát.
- TIFF planar-separated chưa hỗ trợ; AVIF chưa bật; JPEG grayscale 16-bit/lossless báo unsupported.
- CMYK/YCCK cần kiểm tra bằng bộ JPEG mẫu thực tế.
- Telex/IME, font tiếng Việt và tương tác GUI thực tế trên Windows chưa kiểm chứng. Copy/Move/Delete/Trash đã được nối vào GUI (#68), nhưng Open in folder/Open in app, chọn tất cả trừ cột trái và kiểm thử thao tác trên Windows vẫn còn thiếu.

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
| 11 | 2026-12-30 | PR #61–#68: release workflow Windows portable; harden SSIM/aspect-ratio/worker; README; CLI scan pHash + SSIM; ghi benchmark CI 139,24 MP; hủy quét và status tiến độ; file_ops core; GUI Copy/Move/Delete/Trash với xác nhận. |

