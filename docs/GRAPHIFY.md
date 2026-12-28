# Quy trình sử dụng Graphify trong DupDit

Tài liệu này quy định cách agent khai thác Graphify để hiểu code và đánh giá phạm vi thay đổi. Graphify là công cụ điều hướng/index, không phải nguồn chân lý thay cho source code, test hoặc CI.

## Nguyên tắc

1. **Đúng snapshot:** Trước khi dựa vào kết quả, kiểm tra repository, nhánh/commit được index và độ mới. Kết quả chỉ mô tả snapshot đã index; không mặc định đó là HEAD hiện tại hoặc nội dung PR.
2. **Source là chuẩn:** Dùng Graphify để tìm symbol, file và quan hệ; đọc source thực tế trước khi sửa. Không suy ra hành vi chỉ từ tên symbol, summary, semantic match hoặc edge suy luận.
3. **Truy vấn hẹp trước, mở rộng sau:** Bắt đầu bằng file/symbol liên quan trực tiếp. Chỉ mở rộng sang callers, dependencies và tests khi câu hỏi hoặc thay đổi yêu cầu.
4. **Không tối ưu graph bằng cách xóa tùy tiện:** Số node/edge hoặc số community lớn không tự chứng minh graph có vấn đề. Chỉ đề xuất re-index khi có bằng chứng index stale, thiếu hoặc lỗi.
5. **Không coi Graphify là verification:** Quan hệ tới test không chứng minh test đầy đủ; kết quả impact không thay thế review diff, chạy test và CI.

## Quy trình theo loại công việc

### 1. Chưa biết code nằm ở đâu

- Dùng `graphify_rank_files` với câu hỏi cụ thể để xếp hạng file.
- Nếu cần tìm symbol theo tên, dùng `graphify_find`.
- Sau khi có file/symbol ứng viên, đọc source bằng `graphify_node`, `graphify_read_code` hoặc công cụ GitHub/source phù hợp.
- Tránh bắt đầu bằng một câu hỏi quá rộng kiểu “giải thích toàn bộ repository”.

### 2. Tìm hiểu một luồng thực thi

- Dùng `query_graph` để định vị các symbol chính; dùng `skeleton=true` khi chỉ cần chữ ký và cấu trúc.
- Chọn symbol đại diện rồi dùng `graphify_explore` hoặc `graphify_node` để xem định nghĩa và quan hệ lân cận.
- Dùng `graphify_trace` cho đường gọi cụ thể. Mặc định ưu tiên edge gọi đã resolve; edge semantic/inferred chỉ là gợi ý cần xác minh trong source.
- Nếu kết quả có test hoặc helper test lẫn vào implementation, lọc theo file production và truy vấn lại hẹp hơn.

### 3. Chuẩn bị sửa code

- Xác định chính xác file và symbol dự kiến sửa.
- Gọi `graphify_explore(intent="change")` với file/symbol đó để tìm callers, references ngoài phạm vi sửa, implementation cùng interface và test liên kết.
- Có thể dùng `graphify_impact` để xem fan-out trực tiếp; đây là phạm vi bước đầu, không phải toàn bộ transitive impact.
- Dùng `graphify_callers` khi cần biết nơi gọi. Đọc trường `coverage`: `partial` hoặc số lượng bằng 0 không chứng minh rằng không còn caller.
- Dùng `graphify_tests_for` để tìm test ứng viên, sau đó kiểm tra test source và tự chạy các test phù hợp.

### 4. Tìm code trùng hoặc convention

- Chỉ gọi `graphify_patterns` khi task liên quan đến tái sử dụng, code trùng, code có vẻ không dùng hoặc convention hiện có.
- Kết quả pattern/finding là tín hiệu để kiểm tra, không tự động là lý do xóa hoặc refactor.
- Không tạo abstraction mới nếu chưa xác nhận có nhu cầu thực tế và pattern hiện có không đáp ứng.

## Quy tắc riêng cho matching của DupDit

- Mục tiêu sản phẩm hiện tại: tìm các phiên bản của cùng ảnh sau upload/download, nén, resize/giảm độ phân giải và chuyển đổi định dạng; không phải tìm file trùng 100% theo byte.
- Định hướng kiến trúc đã ghi trong hướng dẫn repo: decode + normalize → pHash tìm ứng viên → SSIM xác minh → gom nhóm trực tiếp theo ảnh chuẩn; không ghép bắc cầu.
- **Phải phân biệt định hướng với code đã triển khai.** Index hiện tại có thể phản ánh matcher/hash cũ (ví dụ dHash/exact). Không mô tả pHash + SSIM là đã có nếu source và test hiện tại chưa chứng minh.
- Khi làm matching, bắt đầu từ các file production liên quan như `crates/core/src/matcher.rs`, `group.rs`, `group_store.rs`, `cache/` và pipeline decode/scan thực tế; xác nhận danh sách bằng index/source mới nhất, không coi danh sách này là đầy đủ hay bất biến.
- Với thay đổi thuật toán, lần theo cả đường dữ liệu: decode/normalize → fingerprint/cache → candidate retrieval → verifier → group update. Kiểm tra versioning/cache invalidation và test hồi quy tương ứng.
- Đánh giá chất lượng bằng positive pairs và hard negatives; báo riêng candidate recall, final recall và hard-negative false-positive rate. Không chốt ngưỡng theo kết quả graph hoặc cảm tính.

## Cách viết truy vấn hiệu quả

- Nêu hành vi cụ thể, tên module nếu đã biết, và mục tiêu truy vấn (định vị, call flow, impact hay tests).
- Một truy vấn nên trả lời một câu hỏi. Tách “luồng hoạt động” và “ảnh hưởng khi sửa” thành hai truy vấn nếu kết quả bị nhiễu.
- Giảm `k`, `limit` và `budget` khi chỉ cần định vị; tăng dần khi thiếu bằng chứng.
- Khi kết quả bất thường, kiểm tra freshness và đối chiếu source trước khi truy vấn rộng hơn hoặc yêu cầu re-index.

## Memory của Graphify

- Chỉ lưu quyết định bền vững, invariant, gotcha đã xác minh hoặc lý do thiết kế có giá trị qua nhiều session.
- Mỗi ghi nhớ chỉ chứa một sự kiện/điều quyết định, diễn đạt rõ phạm vi và trạng thái (đã xác minh hay còn giả thuyết).
- Không lưu tiến độ tạm thời, danh sách việc ngắn hạn, suy đoán từ semantic edge hoặc thông tin đã có đầy đủ trong tài liệu repo.
- Ghi nhớ bằng Graphify là intake vào memory, không đồng nghĩa đã được duyệt/xuất bản. Tài liệu trong repo vẫn là nguồn chuẩn cho quyết định của dự án.

## Checklist tối thiểu trước khi kết luận

- [ ] Đã xác nhận repository và snapshot/commit của index.
- [ ] Đã đọc source thật của các symbol/file quan trọng.
- [ ] Đã phân biệt edge resolved với edge inferred/semantic.
- [ ] Đã kiểm tra callers/dependencies/tests phù hợp với phạm vi thay đổi.
- [ ] Không dùng kết quả Graphify thay cho test, review diff hoặc CI.
