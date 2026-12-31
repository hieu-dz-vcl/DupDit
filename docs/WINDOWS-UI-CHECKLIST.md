# Checklist nghiệm thu Windows

Dùng artifact mới nhất từ CI trên Windows 10/11 x64. Chỉ dùng thư mục và file tạm; không thử thao tác ghi trên dữ liệu quan trọng. Đánh dấu **NOT RUN** nếu không thực hiện.

## Giao diện và tiếng Việt

- [ ] Mở `dupdit-app.exe`, cửa sổ hiển thị bình thường.
- [ ] Gõ Telex/IME trong ô đường dẫn; dấu tiếng Việt hiển thị đúng.
- [ ] Thêm thư mục và file có tên tiếng Việt, dấu cách, ký tự đặc biệt; tên hiển thị đầy đủ, không lỗi font.

## Chọn thư mục và quét

- [ ] Chọn lần lượt ít nhất hai thư mục; cả hai được giữ trong danh sách.
- [ ] Kéo-thả đồng thời nhiều thư mục từ Explorer; tất cả thư mục hợp lệ được thêm.
- [ ] Chọn trùng thư mục hoặc kéo-thả file; app xử lý/báo lỗi đúng, không thêm trùng.
- [ ] Bắt đầu quét thư mục thử; tiến độ cập nhật và UI vẫn phản hồi.
- [ ] Hủy quét giữa chừng khi thư mục còn nhiều file; trạng thái báo đã hủy, không công bố kết quả dở dang.
- [ ] Quét lại cùng thư mục; cache không gây lỗi.

## Kết quả

- [ ] Cuộn danh sách lớn (50.000 dòng nếu có fixture); không treo, giật bất thường hoặc tăng RAM liên tục.
- [ ] **Open in folder** mở Explorer và chọn đúng file.
- [ ] **Open in app** mở đúng file bằng ứng dụng mặc định của Windows.

## Copy / Move / Delete / Recycle Bin

Chỉ dùng file tạm có thể phục hồi/xóa và thư mục đích tạm.

- [ ] Copy tạo bản sao; file nguồn vẫn còn.
- [ ] Move chuyển đúng file; Move vào chính thư mục nguồn bị từ chối.
- [ ] Tạo file đích trùng tên; Copy/Move đổi tên đích, không ghi đè.
- [ ] Sửa hoặc xóa file sau khi quét; thao tác bỏ qua file không còn khớp snapshot.
- [ ] Delete mặc định đưa file thử vào Recycle Bin; mở Recycle Bin thấy file và Restore thành công.
- [ ] Hủy hộp xác nhận; file nguồn vẫn nguyên vẹn.
- [ ] Thử xóa vĩnh viễn riêng trên file tạm; xác nhận đúng file trước khi thực hiện.
- [ ] Chọn nhiều file gồm file lỗi và file hợp lệ; kết quả từng file được báo riêng.

## Kết quả kiểm thử

Ghi Windows version, IME/bộ gõ, phiên bản artifact, mục **NOT RUN**, và mô tả/ảnh chụp lỗi. Không đánh dấu đạt theo suy đoán.
