# Decode/hash and multi-hash search benchmark

## Trạng thái

Chưa có số đo được xác nhận trong log CI. Không ghi số liệu ước đoán thay cho peak RSS hoặc thời gian thực tế.

CI Linux hiện chạy test benchmark tổng hợp PNG 11.800×11.800 (139.24 MP), in thời gian tạo fixture, decode, hash và `VmHWM` với giới hạn MemoryBudget 256 MiB. Fixture được tạo ở tiến trình test cha; decode/hash chạy trong tiến trình con riêng để peak RSS không bị ảnh hưởng bởi các test song song hoặc lúc tạo fixture. Khi có workflow run xanh, lấy đúng dòng `M1C_BENCH` từ log làm kết quả. Các test hồi quy định dạng khác kiểm tra decode/hash lặp lại nhưng không tự tạo số đo RSS.

## Đo candidate search chất lượng cao

CLI benchmark hiện tính cả dHash64 và pHash64 trên cùng ảnh xám chuẩn hóa, rồi đếm hợp các cặp ứng viên (dHash OR pHash) sau khi loại cặp trùng. Bộ đếm không lưu toàn bộ danh sách cặp; nó chỉ giữ ứng viên của từng ảnh đang xét. Chạy cùng một thư mục corpus với bản main và branch thử nghiệm, lần lượt corpus khoảng 40.000 và 200.000 ảnh. Ghi số ảnh đã giải mã, số cặp ứng viên, thời gian decode/hash/search và peak RSS. Chỉ số cặp ứng viên thấp hơn không tự động tốt hơn: phải đối chiếu recall trên cặp dương tính đã gán nhãn.

| Corpus | Trạng thái |
|---|---|
| 40.000 ảnh có nhãn | Chưa có dữ liệu để chạy |
| 200.000 ảnh có nhãn | Chưa có dữ liệu để chạy |
| Bản vẽ kiến trúc nét thưa: dương tính và âm tính | Chưa có bộ ảnh chuẩn hóa/gán nhãn |

## Bộ ca bắt buộc

| Ca | Mục tiêu | Trạng thái |
|---|---|---|
| JPEG baseline | Decode + dHash64/pHash64/dHash256 | Có test hồi quy; chưa benchmark |
| JPEG progressive | Đường giải mã progressive và peak RSS | Chưa có fixture xác minh |
| JPEG CMYK/YCCK | Diễn giải màu và hash | Chưa có fixture xác minh |
| PNG non-interlaced | Streaming theo dòng | Có test hồi quy; chưa benchmark |
| PNG Adam7 | Full-frame fallback, peak RSS | Chưa có fixture Adam7 |
| TIFF nhiều strip | Bộ nhớ theo strip | Chưa benchmark |
| TIFF một strip lớn | Peak RSS theo chunk lớn | Chưa benchmark |
| WebP/BMP | Full-frame decode, peak RSS | Có test hồi quy; chưa benchmark |
| 139 MP PNG tổng hợp | Decode/hash, VmHWM và MemoryBudget 256 MiB | Đã thêm benchmark vào test chạy CI; chờ log đo |
| 172 MP | Chặn cấp phát và memory budget | Chưa đo |

## Quy tắc ghi kết quả

Mỗi phép đo phải ghi:
- Commit SHA, hệ điều hành, phiên bản Rust và cấu hình runner.
- Kích thước/định dạng/kiểu màu/kiểu scan của fixture; fixture phải tổng hợp hoặc có nguồn cấp phép rõ ràng.
- Thời gian decode và hash tách riêng, số lần chạy, median và p95.
- Peak resident set size (RSS) của tiến trình đo, không dùng dung lượng file làm đại diện.
- MemoryBudget limit, mức reservation cao nhất và kết quả xử lý giới hạn buffer 2 GiB.

Không kết luận M1c đạt chỉ từ test unit hoặc từ số đo trên runner không ghi rõ cấu hình. Không kết luận search tốt hơn chỉ từ số cặp ứng viên; phải có recall/precision trên corpus được gán nhãn.
