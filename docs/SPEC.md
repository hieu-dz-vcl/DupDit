# Đặc tả sản phẩm DupDit (bản cô đọng cho Agent)

Nguồn: `DupScanner_SPEC.html` trong claude.ai Project "dupdit". File này là bản chuẩn để code theo. Người dùng nói khác trong chat thì người dùng thắng và phải sửa file này.

Nhãn: **[CHỐT]** người dùng đã nói rõ, bắt buộc. **[ĐỀ XUẤT]** mặc định hợp lý, chưa xác nhận. **[SAU]** chưa duyệt, không làm nếu chưa được yêu cầu. **[KHÔNG]** đã từ chối.

## 1. Tóm tắt và bối cảnh

- Chọn thư mục, phần mềm gom ảnh cùng nội dung thành **nhóm**, mỗi nhóm là **một dòng ảnh nằm ngang** để so sánh. Người dùng tick ảnh thừa rồi bấm Delete, Move hoặc Copy.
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

### 4.5 Đánh giá chất lượng matching

- Dataset đa dạng nội dung/phong cách, gồm ảnh nguồn và biến thể qua nhiều mức nén, resize, chuyển đổi định dạng.
- Có hard negatives: ảnh khác nội dung nhưng gần giống về bố cục, màu sắc, texture hoặc chủ thể; chúng phải không bị ghép.
- Báo riêng candidate recall, final recall, hard-negative false-positive rate, số cặp ứng viên, thời gian và RAM.
- Chỉ mục pHash phải được kiểm tra recall so với vét cạn trên cùng tập dữ liệu.
- Ngưỡng chỉ được chốt sau benchmark; không giữ mặc định các ngưỡng dHash cũ.
- Ảnh tốt nhất trong nhóm xếp đầu theo độ phân giải, sau đó dung lượng, EXIF và tie-break hiện có.

### 4.7 Xếp hạng chất lượng (thứ tự cột) **[CHỐT]**
### 4.6 Gom nhóm **[CHỐT]**

- Sắp ảnh theo chất lượng giảm dần. Ảnh tốt nhất chưa thuộc nhóm nào là **ảnh chuẩn** (reference).
- Mọi ảnh khác phải được xác minh **trực tiếp với ảnh chuẩn**, **không ghép bắc cầu** (A~B, B~C không suy ra A~C).
- Quét ngầm gặp ảnh tốt hơn ảnh chuẩn: đổi ảnh chuẩn, xác minh lại mọi thành viên, ai không còn khớp thì tách ra.
- **[ĐỀ XUẤT]** Báo mọi nhóm khớp, không lọc kiểu "chỉ khi bản kia kém chất lượng".
- Nhóm 2 ảnh hiện như một cặp.

### 4.7 Xếp hạng chất lượng (thứ tự cột) **[CHỐT]**: ảnh tốt nhất ở cột ngoài cùng bên trái

1. Độ phân giải (rộng × cao sau khi xoay theo EXIF), cao hơn đứng trước.
2. Dung lượng, cùng độ phân giải thì file nặng hơn đứng trước.
3. Có EXIF camera đứng trước.
4. Hòa nữa: ngày sửa rồi đường dẫn, chỉnh được (ngày cũ hay mới đứng trước: **câu hỏi mở**).

**[ĐỀ XUẤT]** Mỗi cột hiện thêm ước lượng chất lượng nén JPEG (từ bảng lượng tử) và độ nét (phương sai Laplacian trên ảnh thu nhỏ). Chỉ để cảnh báo ảnh độ phân giải cao nhưng mờ, **không tự đổi thứ tự cột**.

### 4.8 Lỗi đã gặp khi thử nghiệm (không được lặp lại)

| Cách làm sai | Hậu quả | Cách đúng |
|---|---|---|
| Chỉ dùng dHash 8×8 để kết luận trùng | Hai ảnh đồ họa nền sáng, có bố cục tương tự nhưng nội dung khác nhau, bị coi là trùng (190/190 cặp khác nhau có khoảng cách ≤ 8) | Luôn xác minh thêm (4.5) |
| Chia dHash thành vài băng, chỉ so ảnh cùng băng | Bỏ sót nhiều (4 băng × 16 bit chỉ tìm ra khoảng 33% cặp ở khoảng cách 8) | Vét cạn hoặc multi-index đủ `max_dist + 1` đoạn |
| Bỏ qua âm thầm nhóm ứng viên quá lớn | Mất kết quả mà không ai biết | Không bỏ qua, hoặc báo rõ |
| Ghép bắc cầu | Kéo vào nhóm ảnh thật ra khác | So trực tiếp với ảnh chuẩn |
| Không đổi TIFF 16-bit về 8-bit | Hash toàn số 0, mọi ảnh loại này giống nhau | Dịch phải 8 bit |
| Xếp hạng theo EXIF hoặc đuôi file trước độ phân giải | Ảnh thu nhỏ có EXIF thắng ảnh gốc lớn hơn | Độ phân giải xếp đầu |
| Đọc DateTimeOriginal ở IFD0 | Luôn coi là không có EXIF | Đọc ở Exif sub-IFD |
| Bỏ qua EXIF Orientation | Ảnh xoay không khớp ảnh gốc | Xoay trước khi hash |
| Dung lượng tối thiểu quá cao | Lọt ảnh PNG dung lượng nhỏ | Ngưỡng chỉnh được, mặc định thấp |
| Không kiểm tra dung lượng trước khi giải mã | File ảnh quá lớn có thể làm tốn RAM hoặc crash | Bỏ qua file trên 200 MiB, ghi vào `skipped.txt` |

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
- Một nhóm chỉ hiện khi ảnh thứ hai của nó đã được quét. Để bản trùng ở thư mục xa hiện sớm: làm bước "phiên bản cùng ảnh" trước và quét xen kẽ giữa các thư mục.
- Nhóm đang hiện nhận ảnh tốt hơn: ảnh mới vào đúng cột trái, **vị trí cuộn ngang được bù** bằng độ rộng cột mới để ảnh đang xem không xê dịch. Cột mới có nhãn "mới" vài giây.

### 5.3 Sắp xếp và lọc

- **[CHỐT]** Sắp xếp dòng theo dung lượng, ngày, vị trí (thư mục).
- **[ĐỀ XUẤT]** Thêm: dung lượng tiết kiệm được, số file trong nhóm, độ giống, độ phân giải, tên. Lọc theo mức trùng, nhóm có ảnh mất EXIF, nhóm có file nhẹ hơn 50% ảnh chuẩn.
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
- **[ĐỀ XUẤT]** Xuất CSV: `group_id, rank, path, width, height, size_bytes, has_exif, match` (rank 1 là ảnh chuẩn; match là giống hệt, cùng pixel hoặc gần giống).

## 7. Tốc độ và điều khiển quét

- Tách pool I/O và pool CPU. Nhận diện HDD hay SSD (IOCTL seek penalty): HDD đọc tuần tự, ít luồng; SSD nhiều luồng.
- **Đo trước khi tối ưu.** Benchmark tách thời gian đọc đĩa khỏi thời gian CPU. Nếu là HDD thì nút thắt là đọc đĩa.
- **[ĐỀ XUẤT]** Tạm dừng, tiếp tục, dừng; hạ ưu tiên CPU và I/O để máy vẫn dùng được; ước tính thời gian còn lại.
- **[SAU]** Liệt kê file bằng bảng MFT khi có quyền admin.
- Mốc tham khảo (máy 2 nhân, dữ liệu giả): so khớp 200.000 ảnh khoảng 18 giây bằng vét cạn; quét trọn 8 ảnh PNG 139 triệu pixel (nền trắng, dễ nén) khoảng 1,4 giây. Bản Rust phải nhanh hơn.

## 8. Nghiệm thu

Tự sinh bộ ảnh mẫu trong thư mục tạm. Kết quả đúng:

| Trường hợp | Kết quả đúng |
|---|---|
| Ảnh gốc 2000×1500 và bản 600×450 có EXIF | Cùng nhóm, bản 2000×1500 ở cột trái |
| WebP 2000×1500 (nhẹ) và JPG 1200×900 (nặng hơn) | Cùng nhóm, WebP ở cột trái (độ phân giải thắng dung lượng) |
| Hai file giống hệt từng byte, tên có dấu, nháy đơn, nháy kép, `&` | Nhóm "giống hệt", đường dẫn hiển thị và copy đúng |
| Hai ảnh có bố cục tương tự nhưng nội dung khác nhau | **Không** cùng nhóm |
| Cùng một ảnh ở hai độ phân giải (PNG và JPG, khoảng 50%) | Cùng nhóm |
| TIFF 16-bit xám: bản gốc và bản thu nhỏ; hai TIFF không liên quan | Gốc và nhỏ cùng nhóm; hai ảnh không liên quan thì không |
| Ảnh có EXIF Orientation = 6 và bản đã xoay thật | Cùng nhóm |
| Chuỗi A, B, C với A và C cách nhau 16 bit | A và B cùng nhóm; C **không** vào nếu không khớp trực tiếp với A |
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

**[SAU]** (chưa duyệt, chỉ làm khi người dùng yêu cầu): bảo vệ khi xóa (so từng byte lần cuối với bản "giống hệt"); hoàn tác; phím tắt; "không phải trùng" nhớ vĩnh viễn và thư mục bảo vệ; quy tắc chọn thông minh; thanh độ nhạy và nhãn mức trùng; bảng tiết kiệm dung lượng; thư mục nhân bản và hardlink NTFS; quét lại gia tăng và kéo thả thư mục.

**[KHÔNG]** (đã từ chối): cửa sổ xem phóng to riêng, chớp qua lại, bản đồ nhiệt khác biệt; khung danh sách nhóm bên trái với nút Next; giao diện web hay cổng localhost; cho ảnh trong nhóm xuống dòng hay chia đều chiều ngang; chặn việc xóa hết file của một nhóm (chỉ hỏi xác nhận).

**Câu hỏi mở** (hỏi người dùng khi tới lúc): dùng cá nhân hay phát cho người khác (quyết định repo public/private, giấy phép, ký số); mặc định Move/Copy ở mục 6 đã đúng ý chưa; giá trị mặc định dung lượng tối thiểu, `max_dist`, ngưỡng khối (chốt sau khi thử dữ liệu thật); tiêu chí hòa cuối khi xếp hạng; có cần HEIC không.
