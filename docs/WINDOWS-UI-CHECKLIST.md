# Kiểm tra giao diện trên Windows

Dùng artifact `dupdit-app-windows-x64` từ CI trên Windows 10/11 x64. Chạy trên thư mục thử; không dùng dữ liệu quan trọng cho các thao tác ghi.

## Khởi động, tiếng Việt và font

- [ ] Mở `dupdit-app.exe`; cửa sổ không lỗi, font dễ đọc.
- [ ] Trong ô đường dẫn, bật bộ gõ Telex/IME đang dùng và gõ `tieengs Vieetj`; kiểm tra dấu hiển thị đúng.
- [ ] Thêm đường dẫn có dấu, ví dụ `C:\Ảnh thử\Đợt 1`; ký tự không bị mất/ô vuông.
- [ ] Tên file có dấu hiển thị đầy đủ trong kết quả.

## Thư mục và quét

- [ ] Chọn thư mục thứ nhất bằng **Chọn thư mục…**; đường dẫn xuất hiện.
- [ ] Thêm thư mục thứ hai; cả hai cùng được giữ và được quét.
- [ ] Chọn lại cùng thư mục; app báo trùng, không thêm lần hai.
- [ ] Kéo-thả đồng thời nhiều thư mục từ Explorer; các thư mục hợp lệ được thêm.
- [ ] Kéo-thả file thay vì thư mục; app báo không hợp lệ.
- [ ] Bấm **Bỏ**; chỉ thư mục tương ứng bị loại.
- [ ] Mở hộp thoại chọn thư mục rồi bấm Cancel; danh sách không đổi.
- [ ] Bắt đầu quét; trạng thái tiến độ thay đổi và UI vẫn phản hồi.
- [ ] Bấm **Hủy quét**; app dừng và báo đã hủy, không hiển thị kết quả một phần.
- [ ] Quét lại cùng dữ liệu; không lỗi khi sử dụng cache.

## Hiệu năng danh sách

- [ ] Nạp tập kết quả thử có ít nhất 50.000 nhóm (nếu chưa có fixture phù hợp, ghi **NOT RUN**); cuộn nhanh lên/xuống.
- [ ] Cuộn liên tục; không treo, nhảy vị trí bất thường hoặc tăng bộ nhớ liên tục.

## Copy / Move / Delete / Trash

Chỉ dùng file thử có thể xóa và thư mục đích tạm.

- [ ] Tick một ảnh và nhiều ảnh; bộ đếm số ảnh đã tick chính xác.
- [ ] Bấm **Delete selected**; vì Thùng rác trên Windows **chưa được cài đặt** (M4), hộp xác nhận báo rõ và nút **Xác nhận** bị khóa khi chưa chọn xóa vĩnh viễn.
- [ ] Hủy hộp xác nhận; file vẫn còn nguyên.
- [ ] Xóa vào Thùng rác: ghi **NOT RUN** cho tới khi M4 được cài đặt.
- [ ] Thử tùy chọn **Xóa vĩnh viễn** riêng trên file thử; chỉ thực hiện sau khi kiểm tra đúng file.
- [ ] Bấm **Move selected**, chọn thư mục đích; xác nhận xong file chuyển sang đích.
- [ ] Bấm **Copy selected**; bản sao xuất hiện ở đích và file nguồn vẫn còn.
- [ ] Tạo file đích trùng tên; Copy/Move không ghi đè, tên mới có hậu tố `(2)`, `(3)`…
- [ ] Sau khi quét, sửa hoặc xóa một file trước khi thao tác; app bỏ qua file không còn khớp snapshot và báo lỗi.
- [ ] Sau Delete/Move, file đã xử lý biến khỏi nhóm; Copy không làm mất file nguồn khỏi nhóm.
- [ ] Move một file vào chính thư mục đang chứa nó; app báo lỗi, file giữ nguyên tên.
- [ ] Move/Delete ảnh ngoài cùng bên trái của nhóm ≥3 ảnh; nhóm hiện **⚠ Quét lại**, tick ảnh trong nhóm thì hộp xác nhận cảnh báo.
- [ ] Sửa một file (giữ nguyên dung lượng) trong lúc đang quét; thao tác trên file đó bị từ chối.
- [ ] Bấm **Hủy quét** khi app còn đang duyệt thư mục lớn; app dừng ngay.
- [ ] Chọn nhiều file, gồm cả file lỗi và file hợp lệ; app xử lý độc lập, báo đúng số thành công/thất bại.

## Thùng rác, Open in folder, Open in app (chưa bật trên giao diện)

Cần Rust và source của branch. Các lệnh chỉ dùng file tạm do test tự tạo.

- [ ] `cargo test -p dupdit-core recycle_bin_ -- --ignored --nocapture`: test đạt; mở Thùng rác thấy file có tên như dòng in ra; bấm Restore được.
- [ ] `cargo test -p dupdit-core manual_reveal_and_open -- --ignored --nocapture`: Explorer mở và chọn đúng file; ảnh mở bằng app mặc định.
- [ ] Đường dẫn dài hơn 260 ký tự: quét được, Copy/Move được (Thùng rác và Open sẽ báo lỗi, không xóa gì).

## Kết quả

Ghi Windows version, IME/bộ gõ, kết quả từng mục và ảnh chụp lỗi. Mục không thực hiện được ghi **NOT RUN**; không đánh dấu đạt theo suy đoán.
