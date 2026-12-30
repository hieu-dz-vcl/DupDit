# Benchmark decode và matching

> Các số đo dHash/exact cũ bên dưới (nếu có) chỉ là lịch sử, không đại diện cho thuật toán matching mục tiêu hiện tại. Theo ADR-020, benchmark matching tiếp theo phải dùng pHash candidate retrieval + SSIM verification và protocol tại `docs/benchmark/near_duplicate_search.md`.

# M1c decode/hash benchmark

## Trạng thái

Đã ghi nhận số đo thực tế đã xác minh từ CI run `#862` (commit `f76d1c4`, job `Linux (fmt, clippy, test)`, https://github.com/hieu-dz-vcl/DupDit/actions/runs/52673005719/job/163008546570):

- `m1c_sparse_png_139mp_benchmark` (PNG tổng hợp `11.800×11.800`, 139.24 MP): `generation_ms=5785`, `decode_ms=3291`, `hash_ms=22`, `peak_rss_kib=Some(10584)` (~10.3 MiB), `budget_limit_bytes=268435456` (256 MiB).

Lưu ý: đây mới là 1 lượt đo trên Linux CI runner (chưa có median/p95 nhiều lượt và chưa đo 172 MP, JPEG progressive, CMYK/YCCK, Adam7).

CI Linux hiện chạy test benchmark tổng hợp PNG 11.800×11.800 (139.24 MP), in thời gian tạo fixture, decode, hash và `VmHWM` với giới hạn MemoryBudget 256 MiB. Fixture được tạo ở tiến trình test cha; decode/hash chạy trong tiến trình con riêng để peak RSS không bị ảnh hưởng bởi các test song song hoặc lúc tạo fixture. Khi có workflow run xanh, lấy đúng dòng `M1C_BENCH` từ log làm kết quả. Các test hồi quy định dạng khác kiểm tra decode/hash lặp lại nhưng không tự tạo số đo RSS.

## Bộ ca bắt buộc

| Ca | Mục tiêu | Trạng thái |
|---|---|---|
| JPEG baseline | Decode/normalize + pHash + SSIM | Có test hồi quy; chưa benchmark |
| JPEG progressive | Đường giải mã progressive và peak RSS | Chưa có fixture xác minh |
| JPEG CMYK/YCCK | Diễn giải màu và hash | Chưa có fixture xác minh |
| PNG non-interlaced | Streaming theo dòng | Có test hồi quy; chưa benchmark |
| PNG Adam7 | Full-frame fallback, peak RSS | Chưa có fixture Adam7 |
| TIFF nhiều strip | Bộ nhớ theo strip | Chưa benchmark |
| TIFF một strip lớn | Peak RSS theo chunk lớn | Chưa benchmark |
| WebP/BMP | Full-frame decode, peak RSS | Có test hồi quy; chưa benchmark |
| 139 MP PNG tổng hợp | Decode/hash, VmHWM và MemoryBudget 256 MiB | Đã đo 1 lượt trên CI #862: decode 3291 ms, hash 22 ms, peak RSS 10.584 KiB (256 MiB budget) |
| 172 MP | Chặn cấp phát và memory budget | Chưa đo |

## Quy tắc ghi kết quả

Mỗi phép đo phải ghi:
- Commit SHA, hệ điều hành, phiên bản Rust và cấu hình runner.
- Kích thước/định dạng/kiểu màu/kiểu scan của fixture; fixture phải tổng hợp hoặc có nguồn cấp phép rõ ràng.
- Thời gian decode và hash tách riêng, số lần chạy, median và p95.
- Peak resident set size (RSS) của tiến trình đo, không dùng dung lượng file làm đại diện.
- MemoryBudget limit, mức reservation cao nhất và kết quả xử lý giới hạn buffer 2 GiB.

Không kết luận M1c đạt chỉ từ test unit hoặc từ số đo trên runner không ghi rõ cấu hình.
