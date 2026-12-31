# Kiểm tra giao diện trên Windows

Dùng artifact `dupdit-app-windows-x64` từ CI trên Windows 10/11 x64. Chỉ dùng thư mục thử do mình tạo; không dùng dữ liệu quan trọng cho thao tác ghi. Mục không chạy phải ghi **NOT RUN**, không suy đoán là đạt.

## Khởi động, tiếng Việt và cache

- [ ] Mở `dupdit-app.exe`; cửa sổ khởi động, không crash.
- [ ] Trong ô đường dẫn, bật Telex/IME đang dùng và gõ `tieengs Vieetj`; dấu hiển thị đúng, con trỏ không nhảy bất thường.
- [ ] Chọn đường dẫn có dấu, ví dụ `C:\Ảnh thử\Đợt 1`; đường dẫn và tên file có dấu hiển thị đầy đủ.
- [ ] Bắt đầu một lượt quét; kiểm tra `cache.db` được tạo/cập nhật **cạnh file executable**, không phải trong thư mục ảnh nguồn.
- [ ] Quét lại cùng dữ liệu; không lỗi khi đọc cache. Cache có thể xóa khi app đã đóng nếu cần kiểm tra tạo lại.

## Chọn thư mục và quét

- [ ] Chọn thư mục thứ nhất bằng **Chọn thư mục…**; đường dẫn xuất hiện.
- [ ] Thêm thư mục thứ hai; cả hai cùng được giữ và quét chéo.
- [ ] Chọn lại cùng thư mục; app không thêm trùng.
- [ ] Kéo-thả đồng thời nhiều thư mục từ Explorer; các thư mục hợp lệ được thêm.
- [ ] Kéo-thả file thay vì thư mục; app báo không hợp lệ.
- [ ] Bấm **Bỏ**; chỉ thư mục tương ứng bị loại.
- [ ] Mở hộp thoại chọn thư mục rồi bấm Cancel; danh sách không đổi.
- [ ] Bắt đầu quét; tiến độ thay đổi và UI vẫn phản hồi.
- [ ] Bấm **Hủy quét** khi đang duyệt/đang matching; app dừng, không công bố nhóm kết quả dở dang.
- [ ] Quét lại cùng dữ liệu; không lỗi khi sử dụng cache.

## Hiệu năng danh sách

- [ ] Nạp tập kết quả thử có **ít nhất 50.000 nhóm** rồi cuộn nhanh lên/xuống.
- [ ] Không treo, không nhảy vị trí bất thường; bộ nhớ không tăng liên tục sau nhiều lượt cuộn.
- [ ] Nếu không có fixture hoặc cách nạp 50.000 nhóm trên artifact hiện tại, ghi **NOT RUN — thiếu fixture**, không thay bằng số nhóm nhỏ hơn.

## Copy / Move / Trash / Delete

Chỉ dùng file thử có thể xóa và thư mục đích tạm. Hộp xác nhận phải hiển thị số file và tổng dung lượng đã chọn.

- [ ] Tick một ảnh rồi nhiều ảnh; số file và tổng dung lượng trong hộp xác nhận đúng.
- [ ] **Copy selected**: bản sao xuất hiện ở đích, file nguồn vẫn còn và vẫn thuộc nhóm.
- [ ] **Move selected**: file chuyển sang đích; file nguồn rời khỏi nhóm.
- [ ] Tạo file đích trùng tên; Copy/Move không ghi đè, tên mới có hậu tố `(2)`, `(3)`…
- [ ] Sau khi quét, sửa một file rồi thử Copy/Move/Delete; file bị bỏ qua vì size hoặc mtime không còn khớp snapshot, có báo lỗi.
- [ ] Xóa một file sau khi quét rồi thử thao tác; app báo file không còn, không làm hỏng các file còn lại.
- [ ] Chọn nhiều file gồm file lỗi và file hợp lệ; xử lý độc lập, báo đúng số thành công/thất bại.
- [ ] **Delete selected** mặc định thử chuyển vào Thùng rác: trên main hiện tại Windows Trash chưa được cài đặt, thao tác phải báo Unsupported/thất bại và file nguồn vẫn còn. Đây là giới hạn đã biết, không đánh dấu Trash đạt.
- [ ] **Xóa vĩnh viễn** là lựa chọn riêng; chỉ thử trên file tạm, kiểm tra đúng file trước khi xác nhận.
- [ ] Sau Move/xóa thành công, file nguồn biến khỏi nhóm; nhóm còn dưới hai ảnh biến khỏi danh sách.

## Kết quả

Ghi Windows version, artifact/commit, IME/bộ gõ, kết quả từng mục và ảnh chụp lỗi. Phân biệt **PASS**, **FAIL** và **NOT RUN**. Không đánh dấu Trash đạt cho tới khi Windows platform có implementation và CI xanh.
