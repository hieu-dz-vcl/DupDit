# DupDit: hướng dẫn cho Claude (đọc đầu tiên mỗi session)

DupDit là phần mềm Windows viết bằng **Rust** để tìm các phiên bản tái mã hóa của cùng một bức ảnh trong thư viện lớn (khoảng 300GB, 40.000 ảnh). Tình huống điển hình: người dùng chụp ảnh, upload lên mạng xã hội rồi tải về; bản tải về có thể bị nén, resize/giảm độ phân giải hoặc đổi định dạng. Mục tiêu là nhận diện các phiên bản đó, giúp người dùng giữ bản có chất lượng hình ảnh tốt hơn và loại bỏ bản kém hơn. Không cần tìm file giống nhau 100% theo byte.

DupDit **không** phải công cụ tìm ảnh cùng chủ đề/na ná nhau. Không nhắm tới crop, watermark, thêm chữ, đổi màu có chủ ý, chỉnh sửa nội dung hoặc ảnh chỉ cùng chủ thể/bố cục. Không định hướng thuật toán, dữ liệu kiểm thử hay giao diện theo một lĩnh vực ảnh cụ thể.

Dự án làm qua **nhiều session**, mỗi session là một chat mới không nhớ gì. Mọi thứ cần biết nằm trong repo này.

## Đọc theo thứ tự

1. `docs/STATUS.md`: đang ở đâu, việc tiếp theo, bẫy đã gặp
2. `docs/ROADMAP.md`: các milestone, việc nhỏ, tiêu chí "xong"
3. `docs/ARCHITECTURE.md`: crate, module, dữ liệu, luồng chạy
4. `docs/SPEC.md`: yêu cầu sản phẩm, đối chiếu khi làm tính năng
5. `docs/DECISIONS.md`: vì sao chọn như vậy, đừng đảo ngược khi chưa hỏi người dùng
6. `docs/GRAPHIFY.md`: quy trình dùng Graphify để truy vấn code, truy vết ảnh hưởng và tránh nhiễu

Bản đặc tả gốc (HTML, đọc cho người) nằm trong claude.ai Project "dupdit", file `DupScanner_SPEC.html`. `docs/SPEC.md` là bản cô đọng để code theo. Nếu hai bản lệch nhau hoặc người dùng nói khác trong chat, người dùng thắng và phải sửa `docs/SPEC.md`.

## Định hướng sản phẩm bắt buộc (xác nhận ngày 2027-01-02)

- Bài toán chính: tìm các phiên bản của **cùng một ảnh nguồn** sau upload/download, nén lại, resize/giảm độ phân giải hoặc chuyển đổi định dạng.
- Hai nhiệm vụ độc lập: (1) xác định các file có cùng nguồn ảnh; (2) đánh giá phiên bản nào giữ lại chất lượng tốt hơn. Không coi điểm tương đồng là điểm chất lượng.
- Độ phân giải cao nhất hoặc dung lượng lớn nhất **không tự động đồng nghĩa** với chất lượng tốt nhất. Bản có cùng độ phân giải vẫn có thể bị nén mạnh; bản nhỏ hơn vẫn có thể rõ hơn bản lớn bị nén/mờ.
- Mục tiêu UX là đề xuất bản tốt hơn và đánh dấu bản kém hơn để người dùng duyệt. Không tự động xóa; mọi thao tác ghi vẫn theo quy tắc an toàn bên dưới.
- Chưa chốt công thức quality score hay trọng số. Trước tiên nghiên cứu Photodedupe (https://github.com/InexplicableMagic/photodedupe) vì có workflow gần mục tiêu; kiểm tra code, thuật toán, giới hạn và license trước khi học/copy. Dùng Czkawka/Krokiet cho tham khảo thuật toán/decoder/cache; DupeGem cho hiệu năng Windows/cache; imagededup cho benchmark precision/recall.
- Không thay pipeline hiện tại chỉ vì thấy dự án khác dùng thuật toán khác. Đối chiếu bằng cùng tập positive variants và hard negatives; mọi thay đổi matching phải có số liệu.

## Quy tắc cứng về an toàn (không bao giờ vi phạm)

1. Quét và xem **chỉ đọc**. Không ghi, không đổi thuộc tính, không đổi ngày sửa của file người dùng.
2. Chỉ ba thao tác ghi: Delete, Move, Copy. Chỉ chạy khi người dùng bấm nút, chỉ trên ảnh đã tick. Không bao giờ tự động xóa.
3. Không bao giờ ghi đè file. Trùng tên thì đổi tên `ten (2).ext`.
4. Trước mỗi thao tác phải kiểm tra lại file còn không, dung lượng và ngày sửa có đổi không. Đổi hoặc mất thì bỏ qua và báo.
5. Test phá hủy chỉ chạy trên thư mục tạm do test tự tạo. Không bao giờ trỏ vào đường dẫn thật của người dùng (như `E:\\`).
6. Delete mặc định vào Thùng rác. Xóa vĩnh viễn là lựa chọn riêng.

## Giới hạn dung lượng ảnh (quyết định mới, bắt buộc)

- **Dung lượng file ảnh tối đa được xử lý: 200 MB (MiB)**. Kiểm tra kích thước file trước khi giải mã.
- File lớn hơn giới hạn phải bỏ qua an toàn, ghi đường dẫn và lý do vào `skipped.txt`; không cố giải mã, không làm dừng toàn bộ lượt quét.
- Không đặt thêm giới hạn megapixel cố định. Ảnh dưới 200 MB vẫn được xử lý nếu decoder hỗ trợ và nằm trong ngân sách bộ nhớ.
- Không đầu tư triển khai streaming decoder chuyên biệt cho ảnh cực lớn hoặc BigTIFF nhiều GB. Ưu tiên decoder thông thường, đơn giản và ổn định cho file trong giới hạn.
- Khi thay đổi code, test cả hai biên: ảnh dưới giới hạn được xử lý; ảnh vượt giới hạn bị bỏ qua và ghi log, không crash.

## Định hướng matching bắt buộc (ADR-020, 2026-12-27)

- Một pipeline duy nhất: decode + normalize → pHash tìm ứng viên → SSIM xác minh → gom nhóm trực tiếp theo ảnh chuẩn.
- pHash không được tự kết luận hai ảnh cùng nguồn; mọi cặp phải qua SSIM. Không ghép bắc cầu.
- Không xây dựng nhiều chế độ hash hoặc mở rộng exact/SamePixels. Các module exact/dHash trong code là di sản của hướng cũ; không lấy chúng làm tiêu chí nghiệm thu mới.
- Không nhắm tới crop, watermark, thêm chữ, chỉnh sửa nội dung hoặc ảnh chỉ cùng chủ thể/bố cục.
- Không tự đặt pHash radius, SSIM threshold hay kích thước chuẩn hóa. Phải benchmark positive pairs và hard negatives; báo candidate recall, final recall và hard-negative false-positive rate.
- Positive data phải mô phỏng luồng sử dụng thật: ảnh gốc và bản upload/download từ nền tảng xã hội, cùng các biến thể nén, resize và đổi định dạng. Giữ cả ảnh chụp đời thường đa dạng.
- Hard negatives phải gồm ảnh chụp khác nhau nhưng cùng cảnh/bố cục/chủ thể hoặc gần nhau về màu/texture; chúng không được ghép nhầm.

## Định hướng đánh giá phiên bản (ADR-022, 2027-01-02)

- Chỉ đánh giá chất lượng **sau khi** các file đã được xác định là cùng ảnh nguồn. Matching score không phải quality score.
- Không dùng độ phân giải, dung lượng hoặc EXIF làm bằng chứng duy nhất. Đặc biệt, cùng độ phân giải không loại trừ việc một bản đã bị nén mạnh.
- Nghiên cứu các tín hiệu có thể đo: độ phân giải hữu dụng, độ sắc nét/chi tiết, artifact nén, clipping/noise nếu có bằng chứng phù hợp, định dạng và thông tin mã hóa. Dung lượng và metadata chỉ là tín hiệu phụ.
- Chưa có công thức, ngưỡng hay thứ tự xếp hạng chất lượng được chốt. Trước khi triển khai cần tạo các cặp cùng nguồn có thứ tự chất lượng được xác nhận, gồm ảnh gốc và bản qua mạng xã hội; đánh giá thứ hạng top-1 và pairwise accuracy.
- Nếu không đủ bằng chứng để xếp hạng chắc chắn, hiển thị so sánh và để người dùng quyết định. Không tự động xóa.

## Quy trình mỗi session

1. Đọc `docs/STATUS.md`, làm tiếp từ "Việc tiếp theo". Mỗi session nên xong trọn một hoặc vài việc nhỏ trong ROADMAP, không dàn trải.
2. Làm theo thứ tự ROADMAP. Việc nào chưa có tiêu chí "xong" rõ thì hỏi người dùng trước khi làm lớn.
3. Trước khi kết thúc, **bắt buộc**:
   - Chạy `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (khi workspace đã có).
   - Tick các việc đã xong trong `docs/ROADMAP.md`.
   - Cập nhật `docs/STATUS.md`: đã làm gì, việc tiếp theo, vấn đề còn treo, cách chạy lại.
   - Quyết định mới hay đổi hướng thì ghi vào `docs/DECISIONS.md`.
   - Commit nhỏ, rõ nghĩa, push lên nhánh công việc; không để việc dang dở mà chưa ghi vào STATUS.
4. Nếu đụng tới code chỉ chạy trên Windows, cuối session đưa người dùng **danh sách việc cần thử trên Windows** (ngắn, từng bước).

## Giới hạn của môi trường cloud (đã kiểm tra)

- Có `cargo` và `rustc` (stable 1.97), tải được crate từ crates.io. Máy yếu (2 nhân), build đầu sẽ chậm.
- **Không cài được target Windows** (`static.rust-lang.org` bị chặn), nên code `cfg(windows)` chỉ biên dịch được trên CI GitHub Actions. Giữ phần đó thật nhỏ và gói trong `crates/core/src/platform/`. Không khẳng định chạy đúng trên Windows nếu chưa có CI xanh hoặc người dùng xác nhận.
- Không chạy được cửa sổ GUI. `crates/core` và `crates/cli` là nơi test tự động; `crates/app` chỉ kiểm tra biên dịch, phần còn lại do người dùng thử trên Windows.
- Dữ liệu thật của người dùng (ổ `E:\\`) không truy cập được. Dùng bộ ảnh mẫu tự sinh từ `crates/testkit`.

## Quy ước

- Docs và chữ trên giao diện: **tiếng Việt**. Riêng các nhãn nút theo đúng đặc tả: `Delete selected`, `Move selected`, `Copy selected`, `Open in folder`, `Open in app`. Tên mã, kiểu dữ liệu, comment trong code: tiếng Anh.
- Mọi tham số matching (pHash radius, SSIM threshold, kích thước chuẩn hóa) phải có tên trong `ScanConfig`, không rải số cứng trong code; chỉ chốt giá trị sau benchmark. Đổi thuật toán/biểu diễn thì tăng `HASH_VERSION`. Đổi thuật toán hash thì tăng `HASH_VERSION` để cache cũ bị bỏ.
- Không thêm tính năng ngoài ROADMAP. Mục "Làm sau" và "Không làm" trong SPEC có hiệu lực.
- Repo đang để **public**. Không commit dữ liệu thật, đường dẫn riêng tư hay ảnh của người dùng.
