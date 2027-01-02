# Đặc tả sản phẩm DupDit (bản cô đọng cho Agent)

Nguồn: `DupScanner_SPEC.html` trong claude.ai Project "dupdit". File này là bản chuẩn để code theo. Người dùng nói khác trong chat thì người dùng thắng và phải sửa file này.

Nhãn: **[CHỐT]** người dùng đã nói rõ, bắt buộc. **[ĐỀ XUẤT]** mặc định hợp lý, chưa xác nhận. **[SAU]** chưa duyệt, không làm nếu chưa được yêu cầu. **[KHÔNG]** đã từ chối.

## 1. Tóm tắt và bối cảnh

- Chọn thư mục, phần mềm tìm và gom các phiên bản tái mã hóa của **cùng một ảnh nguồn** thành **nhóm**, mỗi nhóm là **một dòng ảnh nằm ngang** để so sánh. Tình huống điển hình: chụp ảnh → upload lên mạng xã hội → tải về máy tính; bản tải về có thể bị nén, resize/giảm độ phân giải hoặc đổi định dạng. DupDit đề xuất bản có chất lượng tốt hơn để người dùng giữ lại và loại bỏ bản kém hơn. Người dùng tick ảnh cần xử lý rồi bấm Delete, Move hoặc Copy.
- **Phạm vi sản phẩm [CHỐT]:** công cụ đa dụng cho file ảnh nói chung, không giới hạn theo lĩnh vực, chủ đề, phong cách hay mục đích tạo ảnh. Dữ liệu kiểm thử phải đa dạng về nội dung và kiểu hình ảnh; thuật toán chỉ đánh giá mức tương đồng của ảnh, không suy đoán lĩnh vực.
- **[CHỐT]** Tốc độ là số 1, giao diện không cần đẹp. Một file `.exe`, cửa sổ riêng, không cài đặt, không mở trình duyệt. Quét ngầm: nhóm nào tìm thấy là hiện ngay, quét vẫn tiếp tục. Chỉ xử lý file ảnh có dung lượng tối đa 200 MiB; file lớn hơn được bỏ qua và ghi vào `skipped.txt`.
- Quy mô: ổ `E:\` khoảng 300GB, khoảng 40.000 ảnh ứng viên, đã gặp ảnh tới 172 triệu pixel (ảnh có độ phân giải rất cao).
- Định dạng: `.jpg .jpeg .png .webp .avif .bmp .tif .tiff`.
- Giao diện tiếng Việt, tên file có dấu là bình thường.

## 2. Nguyên tắc an toàn (6 điều, xem thêm CLAUDE.md)

1. Quét và xem chỉ đọc.
2. Chỉ ba thao tác ghi (Delete, Move, Copy), chỉ khi người dùng bấm, chỉ trên ảnh đã tick.
3. Không bao giờ ghi đè. Trùng tên thì đổi tên.
4. Kiểm tra lại (còn file, dung lượng, ngày sửa) trước khi làm. Đổi hoặc mất thì bỏ qua và báo.
5. Test phá hủy chỉ trên thư mục tạm do test tạo.
6. Test bắt buộc: quét xong, sha256 và ngày sửa của thư mục mẫu phải giống hệt trước khi quét.

## 3. Công nghệ và đóng gói

- **[CHỐT]** Rust, Windows 10/11 64-bit. Một file `.exe` portable, cài đặt lưu cạnh file.
- **[CHỐT]** Build trên GitHub Actions (`windows-latest`), phát hành bằng tag kèm checksum. Không ký số (SmartScreen sẽ cảnh báo lần đầu, chấp nhận vì dùng cá nhân).
- **[ĐỀ XUẤT]** Giao diện egui/eframe (không cần WebView2). Phải thử sớm: gõ tiếng Việt có dấu (Telex) trong ô nhập và hiển thị đúng tên file có dấu. Không ổn thì xét Slint hoặc Tauri.
- **[ĐỀ XUẤT]** Cargo workspace: `core`, `cli`, `app`, thêm `testkit` (xem ARCHITECTURE).
- Thư viện gợi ý: `rayon`, `jwalk`/`ignore`, `rusqlite`, `blake3`/`sha2`, `image` + `turbojpeg`, `png`, `tiff`, `kamadak-exif`, `trash`/`IFileOperation`, `rfd`, `windows`. Thay bằng thứ tương đương tốt hơn nếu có.

## 4. Quét và tìm ảnh trùng

### 4.1 Duyệt file

- Chọn một hoặc nhiều thư mục (hộp thoại hoặc kéo thả). Ảnh được so **chéo giữa mọi thư mục đã chọn**.
- Bỏ ảnh có cạnh ngắn < 200px. Dung lượng tối thiểu chỉnh được, **[ĐỀ XUẤT]** mặc định 10KB (một số ảnh có nội dung thưa có thể chỉ vài chục KB).
- Bỏ qua thư mục (không phân biệt hoa thường): `$recycle.bin`, `system volume information`, `node_modules`, `.git`, `cache`, `caches`, `gpucache`, `shadercache`, `thumbnails`, `temp`, `tmp`. Danh sách chỉnh được.
- Không theo symlink và junction. File nằm trong hai thư mục gốc lồng nhau chỉ tính một lần. Hỗ trợ đường dẫn dài trên 260 ký tự (`\\?\`).

### 4.2 Đọc ảnh **[CHỐT]** giới hạn 200 MiB/file

- Kiểm tra dung lượng file trước khi giải mã. File lớn hơn **200 MiB (209.715.200 byte)** phải bỏ qua an toàn và ghi đường dẫn cùng lý do vào `skipped.txt`; không được làm dừng lượt quét.
- Không đặt giới hạn megapixel cố định. Ảnh không vượt giới hạn dung lượng được xử lý nếu decoder hỗ trợ và nằm trong ngân sách bộ nhớ.
- Dùng decoder thông thường, ưu tiên giảm kích thước ảnh sớm nếu thư viện hỗ trợ. Vẫn phải có ngân sách bộ nhớ cho mỗi worker và toàn app.
- Không yêu cầu streaming decoder chuyên biệt cho ảnh cực lớn hoặc hỗ trợ BigTIFF nhiều GB. TIFF thông thường vẫn cần được hỗ trợ theo khả năng của thư viện đã chọn.
- EXIF Orientation 5 đến 8 thì đổi chỗ rộng và cao; xoay trước khi hash.
- Ảnh xám 8-bit: TIFF 16-bit dịch phải 8 bit; ảnh trong suốt ghép lên nền trắng.
- "Có EXIF camera" = có một trong Make (271), Model (272), DateTimeOriginal (36867). DateTimeOriginal nằm trong Exif sub-IFD (0x8769), không phải IFD0.
- File không đọc được: ghi vào `skipped.txt` kèm lý do, quét vẫn chạy.

### 4.3 Dữ liệu lưu mỗi ảnh (cache SQLite)

Đường dẫn, dung lượng, ngày sửa, rộng, cao, EXIF, đuôi file, pHash và ảnh đã chuẩn hóa phục vụ SSIM. Cache khóa theo (đường dẫn, dung lượng, ngày sửa, HASH_VERSION); ảnh không đổi thì không giải mã lại.

### 4.4 Mục tiêu matching: tìm các phiên bản của cùng một ảnh

**[CHỐT]** DupDit tập trung tìm các phiên bản của cùng một ảnh sau khi upload/download qua nền tảng, bị nén lại, giảm độ phân giải/resize hoặc chuyển đổi định dạng. Không cần phát hiện file trùng 100% theo byte hay xây dựng chế độ exact duplicate.

Một pipeline duy nhất:

1. **Decode + normalize:** giải mã, áp dụng EXIF Orientation, chuẩn hóa màu/alpha và tạo biểu diễn ảnh dùng chung.
2. **Tìm ứng viên bằng pHash:** dùng khoảng cách Hamming giữa perceptual hashes để lấy các ảnh có khả năng cùng nguồn.
3. **Xác minh bằng SSIM:** chuẩn hóa hai ảnh về cùng kích thước và dùng Structural Similarity Index để xác minh cấu trúc/nội dung còn tương ứng.
4. **Gom nhóm:** mọi thành viên phải xác minh trực tiếp với ảnh chuẩn; không ghép bắc cầu.

pHash chỉ tìm ứng viên, không phải kết luận trùng. SSIM là cổng xác minh. Kích thước chuẩn hóa, pHash radius, cách tính SSIM và SSIM threshold phải được benchmark trên dữ liệu gán nhãn trước khi chốt; không tự đặt ngưỡng theo cảm tính.

Phạm vi dương tính bắt buộc: cùng ảnh sau nén, resize/giảm độ phân giải và chuyển đổi JPG/PNG/WebP cùng các định dạng được hỗ trợ. Không nhắm tới crop, watermark, thêm chữ, đổi màu có chủ ý, chỉnh sửa nội dung hoặc ảnh chỉ cùng chủ thể/bố cục.

### 4.5 Đánh giá matching và chất lượng phiên bản

**Matching — xác định cùng ảnh nguồn:**
- Dataset positive phải mô phỏng luồng sử dụng thật: ảnh chụp gốc và bản upload/download từ mạng xã hội, gồm nén lại, resize/giảm độ phân giải và chuyển đổi định dạng.
- Dataset phải đa dạng nội dung/phong cách, không thiên về một lĩnh vực ảnh.
- Có hard negatives: ảnh chụp khác nhau nhưng cùng cảnh/bố cục/chủ thể hoặc gần nhau về màu sắc, texture; chúng không được ghép nhầm.
- Báo riêng candidate recall, final recall, hard-negative false-positive rate, số cặp ứng viên, thời gian và RAM. Chia train/validation/held-out theo ảnh nguồn, không để biến thể cùng nguồn rơi vào nhiều tập.
- Chỉ mục pHash phải được kiểm tra recall so với vét cạn trên cùng tập dữ liệu.
- Ngưỡng chỉ được chốt sau benchmark; không giữ mặc định các ngưỡng dHash cũ.

**Quality assessment — chọn phiên bản nên giữ (nhiệm vụ riêng sau matching):**
- Chỉ so sánh chất lượng giữa các file đã được xác định là cùng ảnh nguồn. Similarity score không phải quality score.
- Không mặc định độ phân giải cao nhất hoặc dung lượng lớn nhất là tốt nhất. Cùng độ phân giải vẫn có thể có mức nén và độ nét rất khác nhau; bản nhỏ hơn có thể rõ hơn bản lớn bị nén/mờ.
- Nghiên cứu các tín hiệu: độ phân giải hữu dụng, độ sắc nét/chi tiết, artifact nén và thông tin mã hóa. Dung lượng, định dạng và EXIF là tín hiệu phụ, không phải bằng chứng quyết định đơn lẻ.
- Chưa chốt công thức, trọng số hoặc ngưỡng quality score. Cần cặp cùng nguồn có thứ tự chất lượng được xác nhận (ưu tiên ảnh gốc và bản tải lại từ nền tảng xã hội), rồi đo pairwise accuracy và top-1 ranking accuracy.
- Nếu không đủ bằng chứng để xếp hạng chắc chắn, hiển thị thông tin/so sánh và để người dùng quyết định. Không tự động xóa.

### 4.6 Gom nhóm **[CHỐT]**

- Sắp ảnh theo chất lượng giảm dần. Ảnh tốt nhất chưa thuộc nhóm nào là **ảnh chuẩn** (reference).
- Mọi ảnh khác phải được xác minh **trực tiếp với ảnh chuẩn**, **không ghép bắc cầu**.
- Quét ngầm gặp ảnh tốt hơn ảnh chuẩn: đổi ảnh chuẩn, xác minh lại mọi thành viên; ai không còn khớp thì tách ra.
- Nhóm chỉ xuất hiện khi có ít nhất hai phiên bản được xác minh là cùng ảnh.

### 4.7 Đề xuất phiên bản nên giữ và thứ tự cột

**[CHỐT]** Mục tiêu UX: đặt phiên bản được đánh giá tốt hơn ở bên trái, làm nổi bật các bản kém hơn để người dùng cân nhắc loại bỏ. Matching và quality ranking là hai bước riêng.

**[ĐỀ XUẤT — chưa chốt công thức]** Quality ranking cần kết hợp các tín hiệu có ý nghĩa trực tiếp về chất lượng:
1. Độ phân giải hữu dụng/chi tiết còn giữ lại (không chỉ số pixel danh nghĩa).
2. Độ sắc nét và mức mất chi tiết.
3. Artifact do nén/tái mã hóa.
4. Các tín hiệu bổ trợ như định dạng, thông tin mã hóa, dung lượng và EXIF.

Không được dùng riêng độ phân giải, dung lượng, định dạng hoặc EXIF để kết luận bản tốt nhất. Ví dụ: hai file cùng độ phân giải nhưng một file bị nén mạnh; hoặc file độ phân giải thấp hơn nhưng rõ hơn file lớn bị nén/mờ.

Trước khi triển khai, cần xây dựng dữ liệu cặp cùng nguồn có thứ tự chất lượng được xác nhận và đo pairwise accuracy/top-1 ranking accuracy. Chưa có công thức, trọng số hay ngưỡng được phê duyệt. Khi điểm số không đủ chắc chắn, không ép thứ tự chất lượng; hiển thị các thông tin so sánh để người dùng quyết định.

Các tie-break metadata hiện có (ngày sửa, đường dẫn) chỉ dùng khi chất lượng tương đương/không phân biệt được, không được giả làm chất lượng ảnh. Không tự động xóa file nào.

### 4.8 Lỗi đã gặp khi thử nghiệm (không được lặp lại)

| Cách làm sai | Hậu quả | Cách đúng |
|---|---|---|
| Dùng pHash để tự kết luận cùng ảnh | Ảnh khác nội dung nhưng có thống kê thị giác gần nhau có thể bị ghép | Luôn xác minh bằng SSIM và hard-negative benchmark |
| Chọn ngưỡng pHash/SSIM bằng cảm tính | Bỏ sót hoặc ghép nhầm không kiểm soát | Hiệu chỉnh trên development/validation, báo held-out test |
| Chỉ kiểm tra candidate recall | Có thể tìm được ứng viên nhưng verifier lại loại nhầm | Báo cả candidate recall và final recall |
| Chỉ mục pHash không bảo đảm recall | Bỏ sót phiên bản cùng ảnh | Đối chiếu với vét cạn trên tập kiểm thử |
| Ghép bắc cầu | Kéo vào nhóm ảnh không khớp trực tiếp | So trực tiếp với ảnh chuẩn |
| Bỏ qua EXIF Orientation hoặc xử lý alpha/màu không nhất quán | Cùng ảnh có thể không khớp sau giải mã | Chuẩn hóa nhất quán trước khi tạo pHash/SSIM |
| Không kiểm tra dung lượng trước khi giải mã | File ảnh quá lớn có thể làm tốn RAM hoặc crash | Bỏ qua file trên 200 MiB, ghi vào skipped.txt |

## 5. Giao diện

Một cửa sổ chính là danh sách nhóm cuộn dọc. Mỗi nhóm là một dòng, ảnh nằm ngang, ảnh tốt nhất ngoài cùng bên trái.

### 5.1 Bố cục **[CHỐT]**

- Mỗi nhóm là **một dòng duy nhất**, ảnh cạnh nhau, **không xuống dòng**.
- Mỗi ảnh có: ô tick; thông tin (dung lượng, độ phân giải, có EXIF, ngày, đường dẫn đầy đủ); nút **Open in folder** (mở Explorer và chọn sẵn file, `SHOpenFolderAndSelectItems`); nút **Open in app** (chương trình mặc định của Windows).
- Thanh công cụ: **Delete selected, Move selected, Copy selected**; sắp xếp, bộ lọc, thanh chỉnh cỡ ảnh (Detail ◂━●━▸ Large), điều khiển quét, bộ đếm số nhóm và dung lượng tiết kiệm được.
- Ba nút Delete, Move, Copy tác động lên **mọi ảnh đã tick ở mọi dòng**. Dòng nào xử lý xong thì biến khỏi danh sách.
- **[ĐỀ XUẤT]** Nút "Chọn tất cả trừ cột trái" (chỉ tick, không xóa), có tùy chọn "chỉ các dòng đang nhìn thấy".

### 5.2 Quét ngầm, hiện trực tiếp **[CHỐT]**

- Quét chạy nền. Nhóm tìm thấy là hiện ngay (có thể gom lô, ví dụ mỗi 100 nhóm). Giao diện **không bao giờ đứng**.
- Nhóm mới **nối vào cuối** và không làm nhảy vị trí cuộn. Có bộ đếm "+N mới".
- Một nhóm chỉ hiện khi ảnh thứ hai của nó đã được quét. Để bản trùng ở thư mục xa hiện sớm: làm bước tìm ứng viên pHash trước và quét xen kẽ giữa các thư mục.
- Nhóm đang hiện nhận ảnh tốt hơn: ảnh mới vào đúng cột trái, **vị trí cuộn ngang được bù** bằng độ rộng cột mới để ảnh đang xem không xê dịch. Cột mới có nhãn "mới" vài giây.

### 5.3 Sắp xếp và lọc

- **[CHỐT]** Sắp xếp dòng theo dung lượng, ngày, vị trí (thư mục).
- **[ĐỀ XUẤT]** Thêm: dung lượng tiết kiệm được, số file trong nhóm, độ giống, độ phân giải, tên. Lọc theo độ tương đồng, nhóm có ảnh mất EXIF, nhóm có file nhẹ hơn 50% ảnh chuẩn.
- Sắp xếp chỉ đổi thứ tự **dòng**; thứ tự **cột** luôn theo 4.7. Mặc định nhóm mới nối cuối, chỉ vào đúng chỗ khi bấm sắp xếp lại; có công tắc "chèn trực tiếp".

### 5.4 Cuộn và phóng **[CHỐT]**: ba kiểu cuộn không đụng nhau

- **Cuộn**: lên xuống danh sách nhóm.
- **Ctrl + cuộn**: phóng hoặc thu **cỡ ảnh** liên tục, tới mức một ảnh gần bằng cả cửa sổ.
- **Alt + cuộn**: trượt ngang dòng đang trỏ chuột vào. Có nút ◀ ▶ ở hai đầu dòng. Mỗi dòng nhớ vị trí cuộn riêng.
- **[ĐỀ XUẤT]** Chỉ phóng ảnh, chữ giữ nguyên. Dòng đang trỏ chuột giữ vị trí khi phóng. Nút đặt sẵn Detail và Large, `Ctrl+0` về mặc định. Thêm `Shift` + cuộn và con lăn nghiêng để cuộn ngang.
- **[ĐỀ XUẤT]** Tùy chọn **ghim cột trái**: ảnh tốt nhất đứng yên, các biến thể trượt bên cạnh. Tự tắt khi ảnh to hơn nửa cửa sổ.
- **Ảnh phóng to phải nét**: khi cỡ hiển thị vượt ảnh nhỏ lưu sẵn, giải mã lại từ file gốc đúng cỡ cần, chỉ cho các cột trong khung nhìn cộng một cột kế bên. Chạy luồng nền, hủy được khi cuộn đi, chờ khoảng 150ms sau lần cuộn cuối; trong lúc chờ kéo giãn ảnh nhỏ làm ảnh tạm. Bộ nhớ ảnh phóng to có hạn mức (mặc định khoảng 512MB), bỏ ảnh ít dùng gần đây nhất trước.
- **Danh sách phải ảo hóa**: chỉ vẽ các dòng nhìn thấy (cả chiều ngang trong dòng).

## 6. Xử lý file

- **Delete selected [CHỐT]**: **[ĐỀ XUẤT]** mặc định vào Thùng rác, xóa vĩnh viễn là lựa chọn riêng. Ổ mạng không có Thùng rác thì phải báo rõ.
- **Move selected [CHỐT]**: hộp thoại chọn thư mục đích, file rời khỏi nhóm.
- **Copy selected [CHỐT]**: hộp thoại chọn thư mục đích, **Copy không đổi nhóm** vì file gốc vẫn còn.
- **[ĐỀ XUẤT, chưa xác nhận]** Move và Copy bỏ thẳng file vào thư mục đích (không tạo lại cây thư mục cũ), có tùy chọn "giữ nguyên cấu trúc thư mục". Trùng tên thì `ten (2).ext`.
- **Sau mỗi thao tác [CHỐT]**: Delete và Move đưa file ra khỏi nhóm; nhóm còn ≤ 1 ảnh thì biến khỏi danh sách. Các nhóm khác chứa file đó cũng cập nhật. File biến mất vì lý do khác (xóa trong Explorer) cũng bị loại khi phát hiện.
- **Được phép xóa hết** mọi file của một nhóm. **[ĐỀ XUẤT]** Nếu lựa chọn gồm trọn một nhóm thì hiện hộp xác nhận (tắt được trong cài đặt). Mọi hộp xác nhận xóa ghi số file và tổng dung lượng.
- **[ĐỀ XUẤT]** Nhật ký mọi Delete, Move, Copy (CSV hoặc SQLite cạnh app) để hoàn tác: Move đảo ngược, Delete khôi phục từ Thùng rác.
- **[ĐỀ XUẤT]** Xuất CSV: `group_id, rank, path, width, height, size_bytes, has_exif, match` (rank 1 là ảnh chuẩn; match là phiên bản cùng ảnh đã được pHash + SSIM xác minh).

## 7. Tốc độ và điều khiển quét

- Tách pool I/O và pool CPU. Nhận diện HDD hay SSD (IOCTL seek penalty): HDD đọc tuần tự, ít luồng; SSD nhiều luồng.
- **Đo trước khi tối ưu.** Benchmark tách thời gian đọc đĩa khỏi thời gian CPU. Nếu là HDD thì nút thắt là đọc đĩa.
- **[ĐỀ XUẤT]** Tạm dừng, tiếp tục, dừng; hạ ưu tiên CPU và I/O để máy vẫn dùng được; ước tính thời gian còn lại.
- **[SAU]** Liệt kê file bằng bảng MFT khi có quyền admin.
- Mốc tham khảo (máy 2 nhân, dữ liệu giả): tìm ứng viên pHash và xác minh SSIM trên 200.000 ảnh (đo benchmark thực tế); quét trọn 8 ảnh PNG 139 triệu pixel (nền trắng, dễ nén) khoảng 1,4 giây. Bản Rust phải nhanh hơn.

## 8. Nghiệm thu

Tự sinh bộ ảnh mẫu trong thư mục tạm. Kết quả đúng:

| Trường hợp | Kết quả đúng |
|---|---|
| Ảnh gốc 2000×1500 và bản 600×450 có EXIF | Cùng nhóm, bản 2000×1500 ở cột trái |
| WebP 2000×1500 (nhẹ) và JPG 1200×900 (nặng hơn) | Cùng nhóm, WebP ở cột trái (độ phân giải thắng dung lượng) |
| Hai phiên bản cùng ảnh khác định dạng/độ phân giải, tên có dấu và ký tự đặc biệt | Cùng nhóm; đường dẫn hiển thị và thao tác file đúng |
| Hai ảnh có bố cục tương tự nhưng nội dung khác nhau | **Không** cùng nhóm |
| Cùng một ảnh ở hai độ phân giải (PNG và JPG, khoảng 50%) | Cùng nhóm |
| TIFF 16-bit xám: bản gốc và bản thu nhỏ; hai TIFF không liên quan | Gốc và nhỏ cùng nhóm; hai ảnh không liên quan thì không |
| Ảnh có EXIF Orientation = 6 và bản đã xoay thật | Cùng nhóm |
| Chuỗi A, B, C trong đó C chỉ giống B nhưng không giống trực tiếp A | A và B cùng nhóm; C **không** vào nhóm A |
| File hỏng | Vào `skipped.txt`, quét vẫn chạy tiếp |
| Ảnh có dung lượng ≤ 200 MiB, kể cả ảnh độ phân giải cao | Xử lý được trong ngân sách bộ nhớ |
| Ảnh có dung lượng > 200 MiB | Bị bỏ qua, ghi rõ lý do vào `skipped.txt`, lượt quét tiếp tục |
| Hai bản sửa đổi khác nhau một chữ số kích thước nhỏ | Ghi lại hành vi, không bắt buộc ghép hay không |

Kiểm thử cả hệ thống:

- Quét xong, thư mục mẫu không đổi (sha256 và ngày sửa), số file không đổi.
- Dừng giữa chừng (Ctrl+C và tắt đột ngột) rồi chạy lại phải tiếp tục từ cache, kết quả cuối giống chạy một mạch.
- Delete, Move, Copy trên thư mục tạm: đúng file, nhóm biến mất đúng lúc, nhật ký đúng, không ghi đè khi trùng tên, bỏ qua file đã đổi.
- Benchmark thời gian quét một thư mục mẫu lớn, ghi lại để so sánh.

## 9. Làm sau, không làm, câu hỏi mở

**[SAU]** (chưa duyệt, chỉ làm khi người dùng yêu cầu): bảo vệ khi xóa (so từng byte lần cuối với ảnh chuẩn của nhóm); hoàn tác; phím tắt; "không phải trùng" nhớ vĩnh viễn và thư mục bảo vệ; quy tắc chọn thông minh; thanh độ nhạy và nhãn mức trùng; bảng tiết kiệm dung lượng; thư mục nhân bản và hardlink NTFS; quét lại gia tăng và kéo thả thư mục.

**[KHÔNG]** (đã từ chối): cửa sổ xem phóng to riêng, chớp qua lại, bản đồ nhiệt khác biệt; khung danh sách nhóm bên trái với nút Next; giao diện web hay cổng localhost; cho ảnh trong nhóm xuống dòng hay chia đều chiều ngang; chặn việc xóa hết file của một nhóm (chỉ hỏi xác nhận).

**Câu hỏi mở** (hỏi người dùng khi tới lúc): dùng cá nhân hay phát cho người khác (quyết định repo public/private, giấy phép, ký số); mặc định Move/Copy ở mục 6 đã đúng ý chưa; giá trị mặc định dung lượng tối thiểu, pHash radius, SSIM threshold (chốt sau khi thử dữ liệu thật); tiêu chí hòa cuối khi xếp hạng; có cần HEIC không.
