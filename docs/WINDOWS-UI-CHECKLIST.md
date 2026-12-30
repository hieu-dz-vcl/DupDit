# Kiểm thử thủ công trên Windows

**Môi trường:** Windows 10/11 x64. Dùng dữ liệu thử trong thư mục tạm; không thử thao tác ghi/xóa trên ảnh thật.

## Checklist

### Giao diện và tiếng Việt
- [ ] Mở ứng dụng; chữ tiếng Việt và tên file có dấu hiển thị đúng, không lỗi font/ô vuông.
- [ ] Trong ô nhập, bật bộ gõ đang dùng và gõ Telex: `tieengs Vieetj`; kiểm tra IME hoàn tất thành tiếng Việt có dấu, không mất/kẹt ký tự.
- [ ] Cuộn lên/xuống danh sách **50.000 dòng**; không treo, giật kéo dài, nhảy vị trí hoặc chọn nhầm dòng.

### Chọn thư mục
- [ ] Chọn nhiều thư mục bằng hộp thoại; tất cả thư mục hợp lệ đều được thêm.
- [ ] Kéo-thả nhiều thư mục từ Explorer; tất cả được nhận, không thêm trùng đường dẫn.
- [ ] Hủy hộp thoại hoặc thả file không phải thư mục; danh sách không bị thay đổi sai.

### Thao tác file và xác nhận (PR #68)
Dùng file mẫu có thể khôi phục trong thư mục tạm. Với từng thao tác:
- [ ] **Copy:** hộp xác nhận hiện đúng số file/đích; Cancel không copy, Confirm copy đúng file.
- [ ] **Move:** hộp xác nhận hiện trước khi thực hiện; Cancel giữ nguyên file, Confirm chuyển đúng file.
- [ ] **Delete:** hộp xác nhận hiện trước khi thực hiện; Cancel không xóa, Confirm đưa đúng file vào Thùng rác theo hành vi ứng dụng.
- [ ] **Trash:** hộp xác nhận hiện trước khi đưa file vào Thùng rác; Cancel giữ nguyên file, Confirm đưa đúng file vào Thùng rác.
- [ ] Không thao tác nào ghi đè file đích hoặc tác động file không được chọn.

### File bị bỏ qua
- [ ] Đưa một file ảnh lớn hơn **200 MiB** vào thư mục quét thử; ứng dụng bỏ qua file đó và vẫn tiếp tục quét.
- [ ] Kiểm tra `skipped.txt` được tạo/cập nhật, có đường dẫn file bị bỏ qua và lý do phù hợp (kích thước vượt giới hạn).

### Portable Windows release (PR #61)
- [ ] Tải đúng asset Windows x64 từ GitHub Releases; giải nén/chạy `dupdit-app.exe` mà không cần cài đặt.
- [ ] Kiểm tra checksum của asset nếu release cung cấp checksum; kết quả khớp.
- [ ] Chạy app từ thư mục portable có quyền ghi; cài đặt/dữ liệu portable được tạo cạnh file thực thi theo thiết kế.
- [ ] Đóng rồi mở lại; app khởi động bình thường và cài đặt portable vẫn còn.

## Ghi nhận

- Windows version/build:
- App version hoặc release/tag:
- IME/bộ gõ và kết quả Telex:
- Kết quả: ghi lỗi hoặc bước không thực hiện được; đính kèm ảnh chụp/log nếu có.
