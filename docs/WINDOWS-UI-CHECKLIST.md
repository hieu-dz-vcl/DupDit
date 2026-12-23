# Kiểm tra giao diện trên Windows

Dùng artifact `dupdit-app-windows-x64` của CI trên Windows 10/11 x64.

## Các bước

- [ ] Mở `dupdit-app.exe`; cửa sổ hiển thị bình thường, font ưu tiên là Segoe UI.
- [ ] Cuộn danh sách giả 50.000 nhóm lên/xuống; giao diện không đứng hoặc nhảy bất thường.
- [ ] Trong ô thử Telex, gõ `tieengs Vieetj`; kiểm tra IME đang dùng chuyển thành tiếng Việt có dấu.
- [ ] Kiểm tra tên mẫu `Ảnh_có_dấu_00001_0.jpg` hiển thị đủ dấu, không ô vuông hoặc mất ký tự.
- [ ] Bấm **Chọn thư mục...**, chọn một thư mục; đường dẫn xuất hiện trong danh sách.
- [ ] Chọn thêm thư mục thứ hai; cả hai cùng nằm trong danh sách.
- [ ] Chọn lại cùng thư mục; ứng dụng báo đã có, không thêm bản trùng.
- [ ] Bấm **Bỏ** ở một dòng; chỉ thư mục đó bị loại khỏi danh sách.
- [ ] Kéo thả một thư mục từ Explorer vào cửa sổ; thư mục được thêm.
- [ ] Kéo thả một file hoặc chọn nhầm đường dẫn file; ứng dụng báo không phải thư mục.
- [ ] Mở hộp thoại chọn thư mục rồi bấm Cancel; danh sách không thay đổi.

## Kết quả

Ghi lại Windows version, cách gõ tiếng Việt (Telex/IME nào), kết quả từng mục và ảnh chụp lỗi nếu có. Các nút Delete/Move/Copy đang disabled có chủ đích; bản này chưa quét ảnh thật.
