# M1c decode/hash benchmark

## Trạng thái

Chưa có số đo được xác nhận. Không ghi số liệu ước đoán thay cho peak RSS hoặc thời gian thực tế.

Các test hồi quy hiện có kiểm tra decode và hash lặp lại trên JPEG, PNG, TIFF Gray16, WebP và BMP. Chúng **không** thay thế benchmark bộ nhớ/thời gian.

## Bộ ca bắt buộc

| Ca | Mục tiêu | Trạng thái |
|---|---|---|
| JPEG baseline | Decode + dHash64/dHash256 | Có test hồi quy; chưa benchmark |
| JPEG progressive | Đường giải mã progressive và peak RSS | Chưa có fixture xác minh |
| JPEG CMYK/YCCK | Diễn giải màu và hash | Chưa có fixture xác minh |
| PNG non-interlaced | Streaming theo dòng | Có test hồi quy; chưa benchmark |
| PNG Adam7 | Full-frame fallback, peak RSS | Chưa có fixture Adam7 |
| TIFF nhiều strip | Bộ nhớ theo strip | Chưa benchmark |
| TIFF một strip lớn | Peak RSS theo chunk lớn | Chưa benchmark |
| WebP/BMP | Full-frame decode, peak RSS | Có test hồi quy; chưa benchmark |
| 139–172 MP | Chặn cấp phát và memory budget | Chưa đo |

## Quy tắc ghi kết quả

Mỗi phép đo phải ghi:
- Commit SHA, hệ điều hành, phiên bản Rust và cấu hình runner.
- Kích thước/định dạng/kiểu màu/kiểu scan của fixture; fixture phải tổng hợp hoặc có nguồn cấp phép rõ ràng.
- Thời gian decode và hash tách riêng, số lần chạy, median và p95.
- Peak resident set size (RSS) của tiến trình đo, không dùng dung lượng file làm đại diện.
- MemoryBudget limit, mức reservation cao nhất và kết quả xử lý giới hạn buffer 2 GiB.

Không kết luận M1c đạt chỉ từ test unit hoặc từ số đo trên runner không ghi rõ cấu hình.
