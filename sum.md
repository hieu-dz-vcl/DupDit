# Dup Image Scanner

## 1. Phần mềm này dùng để làm gì?

Dup Image Scanner giúp tìm những bức ảnh bị lưu lặp lại trong máy tính.

Ví dụ: Một bức ảnh được lưu ở thư mục Ảnh, rồi lại được chép sang thư mục Sao lưu. Sau một thời gian, máy có thể có hàng nghìn bức ảnh giống nhau mà người dùng không nhớ chúng nằm ở đâu.

Phần mềm sẽ tìm những ảnh đó, đặt chúng cạnh nhau để người dùng nhìn và quyết định giữ ảnh nào, bỏ ảnh nào.

**Mục tiêu chính:** tìm ảnh trùng nhanh, dễ xem và giúp người dùng dọn dẹp mà không vô tình làm mất ảnh quan trọng.

## 2. Phần mềm làm được những gì?

### Tìm ảnh trùng

- Người dùng chọn một hoặc nhiều thư mục muốn kiểm tra.
- Phần mềm tìm ảnh trong tất cả các thư mục đã chọn và so sánh chúng với nhau.
- Nhận ra ba trường hợp:
  1. **Giống hệt nhau:** hai ảnh giống nhau hoàn toàn.
  2. **Cùng hình ảnh nhưng khác kiểu lưu:** nhìn giống hệt nhau dù được lưu dưới dạng khác nhau.
  3. **Gần giống nhau:** cùng một hình ảnh nhưng có thể đã được thu nhỏ hoặc lưu lại với chất lượng khác.
- Không chỉ nhìn tên ảnh để kết luận. Hai ảnh tên khác nhau vẫn có thể được nhận ra là ảnh trùng.
- Ảnh có kích thước rất lớn vẫn cần được kiểm tra.
- Ảnh bị hỏng hoặc không đọc được sẽ được ghi lại để người dùng biết; việc tìm kiếm vẫn tiếp tục.

### Giúp chọn ảnh nên giữ

Trong mỗi nhóm ảnh trùng, phần mềm xếp ảnh tốt nhất ở bên trái.

Thứ tự ưu tiên là:
1. Ảnh có kích thước rộng và cao lớn hơn.
2. Nếu kích thước bằng nhau, ảnh có dung lượng lớn hơn.
3. Nếu vẫn bằng nhau, ưu tiên ảnh có thông tin từ máy ảnh.
4. Nếu vẫn bằng nhau, dùng ngày chỉnh sửa và vị trí lưu để phân thứ tự.

Ảnh bên trái được gọi là **ảnh chuẩn**. Đây là ảnh nên xem xét giữ lại, nhưng người dùng vẫn tự quyết định.

### Xử lý ảnh thừa

Người dùng có thể đánh dấu những ảnh muốn xử lý rồi chọn một trong ba việc:

- **Xóa:** đưa ảnh vào Thùng rác theo cách mặc định được đề xuất.
- **Di chuyển:** đưa ảnh sang một thư mục khác.
- **Sao chép:** tạo thêm một bản ở thư mục khác, ảnh ban đầu vẫn còn.

Ngoài ra, có thể:
- Mở thư mục đang chứa ảnh.
- Mở ảnh bằng ứng dụng xem ảnh mặc định trên máy.
- Chọn nhanh tất cả ảnh trừ ảnh ở cột bên trái, sau đó bỏ chọn những ảnh muốn giữ.

## 3. Giao diện trông như thế nào?

Phần mềm có **một cửa sổ chính**, không mở trang web hay cửa sổ xem ảnh riêng.

Hãy tưởng tượng màn hình là một danh sách dài gồm nhiều hàng:

- **Mỗi hàng là một nhóm ảnh trùng.**
- Ảnh trong cùng nhóm nằm cạnh nhau theo chiều ngang.
- Ảnh tốt nhất luôn nằm ở ngoài cùng bên trái.
- Những ảnh còn lại lần lượt nằm bên phải.
- Ảnh không bị đẩy xuống hàng thứ hai. Nếu một nhóm có nhiều ảnh, người dùng trượt sang trái hoặc phải để xem tiếp.

Mỗi ảnh có:
- Hình xem trước.
- Ô đánh dấu để chọn ảnh.
- Dung lượng và kích thước ảnh.
- Ngày chỉnh sửa và thông tin liên quan.
- Địa chỉ nơi ảnh đang được lưu.
- Nút mở thư mục chứa ảnh.
- Nút mở ảnh để xem bằng ứng dụng trên máy.

### Thanh công cụ phía trên

Thanh này chứa những nút dùng chung cho cả danh sách:

- Xóa những ảnh đã chọn.
- Di chuyển những ảnh đã chọn.
- Sao chép những ảnh đã chọn.
- Chọn tất cả ảnh trừ ảnh tốt nhất ở bên trái.
- Sắp xếp các hàng theo dung lượng, ngày hoặc vị trí lưu.
- Lọc những nhóm muốn xem.
- Điều chỉnh ảnh xem trước to hoặc nhỏ.
- Theo dõi quá trình tìm kiếm và số dung lượng có thể tiết kiệm.

### Cách di chuyển và phóng to

Có ba cách điều khiển riêng biệt:

- Lăn con lăn chuột: đi lên hoặc xuống giữa các hàng.
- Giữ **Ctrl** rồi lăn chuột: phóng to hoặc thu nhỏ ảnh.
- Giữ **Alt** rồi lăn chuột: trượt sang trái hoặc phải trong hàng đang trỏ chuột.

Hai đầu mỗi hàng cũng có nút mũi tên để trượt ngang.

Mỗi hàng nhớ vị trí đang xem của riêng nó. Khi ảnh mới xuất hiện, phần mềm cố gắng giữ nguyên vị trí người dùng đang nhìn.

## 4. Tìm kiếm diễn ra như thế nào?

Người dùng không phải ngồi chờ đến khi tìm xong tất cả mới được xem kết quả.

1. Chọn các thư mục cần kiểm tra.
2. Bấm bắt đầu tìm kiếm.
3. Phần mềm tìm ảnh và so sánh chúng.
4. Khi tìm được một nhóm có ít nhất hai ảnh, nhóm đó xuất hiện ngay trên màn hình.
5. Trong lúc phần mềm tiếp tục tìm, người dùng vẫn xem ảnh, chọn ảnh và xử lý những nhóm đã xuất hiện.
6. Nhóm mới được thêm xuống cuối danh sách, không tự làm người dùng bị nhảy sang vị trí khác.

Phần mềm cần có khả năng tạm dừng, tiếp tục hoặc dừng tìm kiếm. Máy vẫn nên sử dụng được trong lúc tìm.

## 5. Những nguyên tắc an toàn quan trọng

Đây là phần bắt buộc phải làm đúng:

- Chỉ tìm kiếm và xem ảnh thì không được thay đổi bất cứ ảnh nào.
- Không tự ý xóa ảnh.
- Chỉ xóa, di chuyển hoặc sao chép khi người dùng đã chọn ảnh và bấm nút.
- Không bao giờ ghi đè lên ảnh đang có. Nếu nơi nhận đã có ảnh trùng tên, phải đổi tên bản mới.
- Trước khi xử lý, cần kiểm tra ảnh vẫn còn và chưa bị thay đổi. Nếu có thay đổi, bỏ qua ảnh đó và báo cho người dùng.
- Khi xóa, cần cho người dùng biết số ảnh và tổng dung lượng sẽ bị xóa.
- Người dùng vẫn được phép xóa tất cả ảnh trong một nhóm sau khi xác nhận.

**Nguyên tắc dễ nhớ: phần mềm chỉ tìm và đề xuất; người dùng mới là người quyết định ảnh nào bị xóa hoặc di chuyển.**

## 6. Những điều phần mềm không làm

Theo thiết kế hiện tại, phần mềm không có:

- Cửa sổ riêng để xem ảnh phóng to.
- Hiệu ứng nhấp nháy để so sánh hai ảnh.
- Bản đồ màu thể hiện chỗ khác nhau giữa hai ảnh.
- Danh sách nhóm riêng ở bên trái để lần lượt bấm nút xem từng nhóm.
- Giao diện chạy trong trình duyệt.
- Cách tự động chia ảnh trong một nhóm thành nhiều hàng.

## 7. Những ý tưởng có thể bổ sung sau này

Đây chưa phải những chức năng đã được chốt. Chỉ thực hiện khi có yêu cầu:

- Nhớ những ảnh người dùng đã xác nhận là không trùng.
- Đánh dấu những thư mục cần bảo vệ, không bao giờ xóa ảnh bên trong.
- Có nút hoàn tác một số thao tác vừa thực hiện.
- Dùng bàn phím để chọn ảnh và di chuyển giữa các hàng.
- Tự chọn ảnh theo quy tắc, ví dụ giữ ảnh có thông tin máy ảnh.
- Thống kê dung lượng có thể tiết kiệm theo từng thư mục.
- Nhận ra cả những thư mục bị chép lặp.
- Lần sau chỉ kiểm tra những ảnh mới hoặc đã thay đổi.

## 8. Hình dung ngắn gọn

Hãy tưởng tượng bạn có một căn phòng chứa 40.000 tấm ảnh, trong đó nhiều tấm bị chép đi chép lại.

Dup Image Scanner giống như một người phụ giúp:
- Đi tìm những tấm ảnh giống nhau.
- Xếp chúng thành từng hàng để bạn dễ so sánh.
- Đặt tấm có chất lượng tốt nhất bên trái.
- Để bạn đánh dấu những tấm không cần giữ.
- Chỉ thực hiện xóa, di chuyển hoặc sao chép khi bạn ra lệnh.

**Một câu để nhớ:** Dup Image Scanner là phần mềm giúp tìm ảnh trùng, so sánh chúng ngay trên một màn hình và dọn dẹp ảnh thừa một cách an toàn.
