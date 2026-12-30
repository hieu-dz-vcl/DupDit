# DupDit

## 1. Mục đích

DupDit là phần mềm Windows viết bằng Rust để tìm **các phiên bản của cùng một ảnh** trong nhiều thư mục. Một ảnh vẫn được xem là cùng ảnh sau khi:

- Được nén lại, chẳng hạn JPEG.
- Bị resize hoặc giảm độ phân giải.
- Được chuyển sang định dạng khác như JPG, PNG hoặc WebP.
- Được upload/download qua nền tảng làm thay đổi cách lưu ảnh.

Mục tiêu là tìm lại các phiên bản của cùng ảnh, đặt chúng cạnh nhau và giúp người dùng chọn bản nên giữ. DupDit không nhằm tìm mọi ảnh có nội dung hoặc bố cục tương tự.

## 2. Cách matching — một pipeline duy nhất

Theo ADR-020, mọi ảnh được xử lý theo cùng một luồng:

1. **Decode + normalize:** giải mã ảnh và chuẩn hóa dữ liệu để so sánh.
2. **pHash tìm ứng viên:** dùng khoảng cách Hamming để tìm những cặp có khả năng là phiên bản của cùng ảnh.
3. **SSIM xác minh:** chỉ chấp nhận cặp vượt qua bước xác minh SSIM; pHash không tự kết luận hai ảnh trùng.
4. **Gom nhóm theo ảnh chuẩn:** mỗi thành viên phải khớp trực tiếp với ảnh chuẩn. Không ghép bắc cầu.

Các ngưỡng pHash, SSIM và tham số chuẩn hóa chỉ được chốt bằng benchmark trên positive pairs và hard negatives. Cần theo dõi candidate recall, final recall và hard-negative false-positive rate.

**Không có pipeline hoặc chế độ matching riêng cho file trùng byte, exact hash, SamePixels hay dHash.** Không mở rộng các nhánh/thuật toán di sản này thành tính năng sản phẩm. Phạm vi nhận diện không bao gồm crop, watermark, thêm chữ, chỉnh sửa nội dung có chủ ý hoặc chỉ giống chủ thể/bố cục.

## 3. Kết quả hiển thị và chọn ảnh

- Một cửa sổ chính, danh sách cuộn dọc; mỗi nhóm là một hàng ảnh nằm ngang.
- Ảnh chuẩn nằm ở cột trái; các thành viên còn lại được xếp theo chất lượng.
- Thứ tự chất lượng: độ phân giải, dung lượng, thông tin EXIF, ngày sửa và đường dẫn.
- Người dùng có thể xem preview, mở ảnh bằng ứng dụng mặc định hoặc mở thư mục chứa ảnh.
- Có thể chọn ảnh riêng lẻ hoặc chọn nhanh các ảnh không nằm ở cột trái.
- Kết quả matching được hiển thị trong giao diện; tiến độ và khả năng hủy quét được xử lý ở worker.

## 4. Thao tác file và an toàn

Người dùng có thể chọn ảnh rồi thực hiện:

- **Delete selected:** xóa theo cơ chế an toàn đã cấu hình, mặc định dùng Thùng rác.
- **Move selected:** di chuyển sang thư mục đích.
- **Copy selected:** sao chép sang thư mục đích.

Các thao tác phải xác minh file vẫn tồn tại và chưa thay đổi so với lúc quét; không ghi đè file đích. Chỉ xử lý những file người dùng đã chọn và xác nhận. Quét và xem ảnh không được sửa dữ liệu nguồn.

## 5. Công nghệ và đóng gói

- Rust, Windows 10/11 64-bit.
- Giao diện desktop egui/eframe, không chạy trong trình duyệt.
- Bản Windows portable; GitHub Actions build và phát hành kèm checksum.
- Cache SQLite phục vụ tái sử dụng dữ liệu ảnh đã xử lý.
- Giới hạn file ảnh 200 MiB; file vượt giới hạn được bỏ qua có ghi lý do, không làm dừng toàn bộ lượt quét.

## 6. Phạm vi không làm

- Không tìm file trùng 100% theo byte như một mục tiêu/chế độ riêng.
- Không duy trì pipeline exact, dHash hoặc SamePixels song song với pHash + SSIM.
- Không ghép nhóm bắc cầu.
- Không nhận diện ảnh đã chỉnh sửa nội dung, crop, watermark hoặc chỉ tương tự về chủ thể/bố cục.
- Không có cửa sổ xem ảnh phóng to riêng, hiệu ứng chớp ảnh hay bản đồ nhiệt khác biệt.
- Không tự động xóa hoặc di chuyển file.

## 7. Trạng thái phát triển

Sau PR #68, main đã có pipeline pHash + SSIM được tích hợp vào GUI worker và CLI; đã có tiến độ/hủy quét, thao tác Copy/Move/Delete có xác minh và giao diện xác nhận. Các giới hạn, phần chưa nghiệm thu và công việc tiếp theo được ghi trong `PROJECT_STATE.md` và `docs/STATUS.md`.

PR #69 đang mở, không được tính là chức năng đã có trên main cho tới khi được merge.
