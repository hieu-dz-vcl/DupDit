# DupDit: hướng dẫn cho Claude (đọc đầu tiên mỗi session)

DupDit là phần mềm Windows viết bằng **Rust** để tìm các phiên bản của cùng một ảnh trong tập hợp file ảnh nói chung (khoảng 300GB, 40.000 ảnh), đặc biệt sau khi upload/download qua nền tảng, nén lại, giảm độ phân giải hoặc chuyển đổi định dạng. Hỗ trợ nhiều nội dung ảnh và định dạng phổ biến; không được định hướng thuật toán, dữ liệu kiểm thử hay giao diện theo một lĩnh vực hoặc chủ đề ảnh cụ thể. Phần mềm gom ảnh cùng nội dung thành nhóm, mỗi nhóm hiện thành một dòng ảnh nằm ngang, người dùng tick ảnh thừa rồi bấm Delete, Move hoặc Copy. Tên cũ trong bản đặc tả: "Dup Image Scanner".

Dự án làm qua **nhiều session**, mỗi session là một chat mới không nhớ gì. Mọi thứ cần biết nằm trong repo này.

## Đọc theo thứ tự

1. `docs/STATUS.md`: đang ở đâu, việc tiếp theo, bẫy đã gặp
2. `docs/ROADMAP.md`: các milestone, việc nhỏ, tiêu chí "xong"
3. `docs/ARCHITECTURE.md`: crate, module, dữ liệu, luồng chạy
4. `docs/SPEC.md`: yêu cầu sản phẩm, đối chiếu khi làm tính năng
5. `docs/DECISIONS.md`: vì sao chọn như vậy, đừng đảo ngược khi chưa hỏi người dùng
6. `docs/GRAPHIFY.md`: quy trình dùng Graphify để truy vấn code, truy vết ảnh hưởng và tránh nhiễu

Bản đặc tả gốc (HTML, đọc cho người) nằm trong claude.ai Project "dupdit", file `DupScanner_SPEC.html`. `docs/SPEC.md` là bản cô đọng để code theo. Nếu hai bản lệch nhau hoặc người dùng nói khác trong chat, người dùng thắng và phải sửa `docs/SPEC.md`.

## Quy tắc cứng về an toàn (không bao giờ vi phạm)

1. Quét và xem **chỉ đọc**. Không ghi, không đổi thuộc tính, không đổi ngày sửa của file người dùng.
2. Chỉ ba thao tác ghi: Delete, Move, Copy. Chỉ chạy khi người dùng bấm nút, chỉ trên ảnh đã tick. Không bao giờ tự động xóa.
3. Không bao giờ ghi đè file. Trùng tên thì đổi tên `ten (2).ext`.
4. Trước mỗi thao tác phải kiểm tra lại file còn không, dung lượng và ngày sửa có đổi không. Đổi hoặc mất thì bỏ qua và báo.
5. Test phá hủy chỉ chạy trên thư mục tạm do test tự tạo. Không bao giờ trỏ vào đường dẫn thật của người dùng (như `E:\`).
6. Delete mặc định vào Thùng rác. Xóa vĩnh viễn là lựa chọn riêng.

## Giới hạn dung lượng ảnh (quyết định mới, bắt buộc)

- **Dung lượng file ảnh tối đa được xử lý: 200 MB (MiB)**. Kiểm tra kích thước file trước khi giải mã.
- File lớn hơn giới hạn phải bỏ qua an toàn, ghi đường dẫn và lý do vào `skipped.txt`; không cố giải mã, không làm dừng toàn bộ lượt quét.
- Không đặt thêm giới hạn megapixel cố định. Ảnh dưới 200 MB vẫn được xử lý nếu decoder hỗ trợ và nằm trong ngân sách bộ nhớ.
- Vẫn phải giới hạn bộ nhớ cho mỗi worker/toàn ứng dụng và xử lý lỗi decoder an toàn.
- Không đầu tư triển khai streaming decoder chuyên biệt cho ảnh cực lớn hoặc BigTIFF nhiều GB. Ưu tiên decoder thông thường, đơn giản và ổn định cho file trong giới hạn.
- Khi thay đổi code, test cả hai biên: ảnh dưới giới hạn được xử lý; ảnh vượt giới hạn bị bỏ qua và ghi log, không crash.

## Định hướng matching bắt buộc (ADR-020, 2026-12-27)

- Mục tiêu là tìm các phiên bản của cùng một ảnh sau nén, resize/giảm độ phân giải và chuyển đổi định dạng. Không cần tìm file trùng 100% theo byte.
- Một pipeline duy nhất: decode + normalize → pHash tìm ứng viên → SSIM xác minh → gom nhóm trực tiếp theo ảnh chuẩn.
- pHash không được tự kết luận hai ảnh cùng nguồn; mọi cặp phải qua SSIM. Không ghép bắc cầu.
- Không xây dựng nhiều chế độ hash hoặc mở rộng exact/SamePixels. Các module exact/dHash trong code là di sản của hướng cũ; không lấy chúng làm tiêu chí nghiệm thu mới.
- Không nhắm tới crop, watermark, thêm chữ, chỉnh sửa nội dung hoặc ảnh chỉ cùng chủ thể/bố cục.
- Không tự đặt pHash radius, SSIM threshold hay kích thước chuẩn hóa. Phải benchmark positive pairs và hard negatives; báo candidate recall, final recall và hard-negative false-positive rate.
- Giữ bộ dữ liệu đa dạng, không thiên về một lĩnh vực ảnh.

## Quy trình mỗi session

1. Đọc `docs/STATUS.md`, làm tiếp từ "Việc tiếp theo". Mỗi session nên xong trọn một hoặc vài việc nhỏ trong ROADMAP, không dàn trải.
2. Làm theo thứ tự ROADMAP. Việc nào chưa có tiêu chí "xong" rõ thì hỏi người dùng trước khi làm lớn.
3. Trước khi kết thúc, **bắt buộc**:
   - Chạy `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (khi workspace đã có).
   - Tick các việc đã xong trong `docs/ROADMAP.md`.
   - Cập nhật `docs/STATUS.md`: đã làm gì, việc tiếp theo, vấn đề còn treo, cách chạy lại.
   - Quyết định mới hay đổi hướng thì ghi vào `docs/DECISIONS.md`.
   - Commit nhỏ, rõ nghĩa, push lên `main`. Không để việc dang dở mà chưa ghi vào STATUS.
4. Nếu đụng tới code chỉ chạy trên Windows, cuối session đưa người dùng **danh sách việc cần thử trên Windows** (ngắn, từng bước).

## Giới hạn của môi trường cloud (đã kiểm tra)

- Có `cargo` và `rustc` (stable 1.97), tải được crate từ crates.io. Máy yếu (2 nhân), build đầu sẽ chậm.
- **Không cài được target Windows** (`static.rust-lang.org` bị chặn), nên code `cfg(windows)` chỉ biên dịch được trên CI GitHub Actions. Giữ phần đó thật nhỏ và gói trong `crates/core/src/platform/`. Không khẳng định chạy đúng trên Windows nếu chưa có CI xanh hoặc người dùng xác nhận.
- Không chạy được cửa sổ GUI. `crates/core` và `crates/cli` là nơi test tự động; `crates/app` chỉ kiểm tra biên dịch, phần còn lại do người dùng thử trên Windows.
- Dữ liệu thật của người dùng (ổ `E:\`) không truy cập được. Dùng bộ ảnh mẫu tự sinh từ `crates/testkit`.

## Quy ước

- Docs và chữ trên giao diện: **tiếng Việt**. Riêng các nhãn nút theo đúng đặc tả: `Delete selected`, `Move selected`, `Copy selected`, `Open in folder`, `Open in app`. Tên mã, kiểu dữ liệu, comment trong code: tiếng Anh.
- Mọi tham số matching (pHash radius, SSIM threshold, kích thước chuẩn hóa) phải có tên trong `ScanConfig`, không rải số cứng trong code; chỉ chốt giá trị sau benchmark. Đổi thuật toán/biểu diễn thì tăng `HASH_VERSION`. Đổi thuật toán hash thì tăng `HASH_VERSION` để cache cũ bị bỏ.
- Không thêm tính năng ngoài ROADMAP. Mục "Làm sau" và "Không làm" trong SPEC có hiệu lực.
- Repo đang để **public**. Không commit dữ liệu thật, đường dẫn riêng tư hay ảnh của người dùng.
