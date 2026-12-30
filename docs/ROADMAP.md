# Lộ trình DupDit

Mỗi mục `[ ]` là một việc nhỏ làm được trong một phần session. **Xong khi** là tiêu chí kiểm được. Làm theo thứ tự; milestone sau dựa trên milestone trước. Tick `[x]` ngay khi xong và cập nhật `STATUS.md`.

Chú thích: 🐧 làm và test được hoàn toàn trên cloud (Linux). 🪟 cần người dùng thử trên Windows (hoặc CI Windows).

## M0. Khởi tạo 🐧

- [x] Cargo workspace: `crates/core`, `crates/testkit`, `crates/cli`, `crates/app` (app tạm chỉ mở cửa sổ trống), `rust-toolchain.toml` (stable), `rustfmt.toml`, `clippy` sạch
- [x] `.gitignore`, README ngắn (mục đích, cách build, link docs)
- [x] CI `ci.yml`: ubuntu (fmt, clippy, test) và windows (build, test, upload artifact `dupdit-app.exe`) — chờ push và xác nhận trên GitHub Actions
- [x] Khung `core`: `config` (`ScanConfig`, `HASH_VERSION`), `platform` (trait + stub + khung `windows`), kiểu dữ liệu mục 3 kiến trúc

**Xong khi**: `cargo test --workspace` xanh trên CI cả hai hệ điều hành; artifact `.exe` tải về mở ra cửa sổ trống (người dùng xác nhận 🪟).

## M1. Core + CLI 🐧 (phần lớn công việc nằm ở đây)

### M1a. `testkit`: bộ ảnh mẫu
- [x] Hàm sinh ảnh tổng hợp (có cấu trúc, không phải nhiễu thuần): ảnh "chụp", ảnh đồ họa có cấu trúc, bố cục lặp lại và nội dung khác nhau
- [x] Sinh đủ các trường hợp bảng nghiệm thu SPEC mục 8 vào thư mục tạm (trừ khi cần định dạng chưa có bộ giải mã), kèm "đáp án" mong đợi (danh sách nhóm đúng)
- [x] Tiện ích chụp "dấu vân tay" thư mục (sha256 + ngày sửa) cho bất biến "quét không ghi"

**Xong khi**: test của `testkit` tự kiểm các ảnh sinh ra đúng kích thước/định dạng; tên file có dấu, nháy, `&` tạo được.

### M1b. Duyệt file và xếp hạng (exact là phần code lịch sử, không còn là yêu cầu)
- [x] `walk`: lọc đuôi, dung lượng tối thiểu, thư mục bỏ qua, không theo symlink/junction, chống thư mục gốc lồng nhau, round-robin giữa các gốc
- [x] Code lịch sử có `exact`; không còn là tiêu chí sản phẩm và không được mở rộng. Xem ADR-020 về việc thay thế/gỡ bỏ sau.
- [x] `rank::cmp_quality` + test

**Xong khi**: test các cặp giống hệt (kể cả tên đặc biệt) ra đúng nhóm; thư mục lồng nhau không đếm hai lần.

### M1c. Giải mã theo luồng và hash
- [x] JPEG (thu nhỏ DCT 1/2, 1/4, 1/8), giữ kích thước gốc và EXIF Orientation
- [x] PNG đọc theo dòng; Adam7 có full-frame fallback. TIFF strips/tile, TIFF 16-bit; strip chuyển từng hàng xám, tile giữ một tile-row buffer.
- [x] WebP/BMP giải mã qua `image`; EXIF Orientation, `has_exif`, alpha nền trắng, 16-bit → 8-bit, area average về 256×256.
- [ ] TIFF planar-separated; AVIF (ADR-011); JPEG grayscale 16-bit/lossless.
- [x] Hash dHash cũ đã có trong code; phần này là di sản, sẽ được thay bằng pHash theo M1e/ADR-020
- [x] Test hồi quy decode/hash cho JPEG, PNG, TIFF Gray16, WebP, BMP; test file lỗi và kiểm tra MemoryBudget được nhả
- [x] Ngân sách bộ nhớ dùng chung (semaphore theo byte), RAII và cấp phát bộ đệm có báo lỗi
- [ ] Đo đỉnh RAM thật cho JPEG progressive, PNG Adam7, TIFF một strip lớn và WebP/BMP; rà lại chốt 2 GiB
- [x] Đo PNG tổng hợp 139,24 MP trên Linux CI: decode 3.291 ms, hash 22 ms, peak RSS 10.584 KiB, MemoryBudget 256 MiB (một lượt; xem `docs/BENCH.md`)
- [ ] Đo ảnh 172 MP và các trường hợp định dạng còn thiếu; chưa suy rộng số đo 139 MP sang các trường hợp này
- [ ] **Đo** kích thước `gray256` nén thật và thời gian giải mã trên bộ mẫu; ghi vào STATUS/DECISIONS
- [ ] Quyết định AVIF (ADR-011): thử build `image` + AVIF trên CI Windows; nếu khó thì để tùy chọn

**Xong khi**: ảnh 139 triệu pixel giả lập quét được với bộ nhớ đỉnh không tăng theo kích thước (đo bằng test); các ca EXIF Orientation, TIFF 16-bit, PNG alpha ra hash đúng kỳ vọng.

### M1d. Cache và tiếp tục
- [x] `cache` SQLite theo lược đồ kiến trúc mục 6, ghi theo lô, WAL, kiểm `hash_version`
- [x] `skipped.txt` và bảng `skipped`
- [x] Test dừng giữa chừng (kill) rồi chạy lại cho kết quả như chạy một mạch

**Xong khi**: chạy lần hai trên thư mục không đổi không giải mã lại file nào (đếm được); đổi một file thì chỉ file đó được xử lý lại.

### M1e. Matching phiên bản cùng ảnh: pHash + SSIM

- [x] Chuẩn hóa ảnh đầu vào dùng chung cho pHash và SSIM (EXIF Orientation, màu, alpha): `normalize`. ICC profile chưa được xử lý (giới hạn đã ghi và có test ghim hành vi).
- [x] Tạo pHash và candidate retrieval: `phash` + quét vét cạn `u64` XOR/popcount trong `version_match`. Chưa có chỉ mục nên chưa có gì để đối chiếu recall; candidate recall trên positive pairs đo ở benchmark.
- [x] `version_match` xác minh ứng viên bằng SSIM trên ảnh đã chuẩn hóa; ngưỡng vẫn provisional, chờ benchmark
- [x] GUI worker và CLI `dupdit scan` đã chuyển sang `find_version_groups` (PR #59, #64)
- [ ] Chuyển `Scanner`/`GroupStore` và cache sang pipeline pHash + SSIM; code dHash/BK-tree/SamePixels cũ vẫn còn
- [ ] Cập nhật GroupStore để mọi thành viên xác minh trực tiếp với ảnh chuẩn; giữ bất biến không bắc cầu.
- [ ] Loại exact/SamePixels khỏi kết quả và luồng sản phẩm; chỉ gỡ code cũ khi pipeline mới có test thay thế.
- [x] Bộ test positive: nén JPEG nhiều mức, resize nhiều tỷ lệ, JPG/PNG/WebP/BMP chuyển đổi (`crates/core/tests/version_match.rs`, ảnh tổng hợp, chỉ kiểm cơ chế, không phải benchmark).
- [ ] Bộ hard-negative: ảnh khác nội dung nhưng cùng chủ thể, bố cục, màu hoặc texture.
- [ ] Báo candidate recall, final recall, hard-negative FPR, candidate volume, thời gian và RAM; đánh giá trên held-out test.

**Xong khi**: tìm được các biến thể thuộc phạm vi mà không ghép hard negatives; kết quả có số liệu benchmark lặp lại được. Không chấp nhận chỉ vì unit tests xanh.

### M1f. `Scanner`, CLI, benchmark
- [x] `dupdit exact`: kiểm tra thư mục đầu vào, in nhóm exact, dung lượng thu hồi và lý do bỏ qua
- [x] `dupdit bench` bước đầu: đo riêng duyệt thư mục và băm/gom nhóm exact; không ghi file nguồn
- [x] `scan`: ghép pipeline mục 4, `ScanHandle` (sự kiện, tạm dừng/tiếp tục/dừng), nhận diện HDD/SSD qua `Platform`
- [x] `dupdit scan <thư_mục...>`: in nhóm phiên bản theo pHash + SSIM và xuất CSV (`--csv`); giữ chế độ chỉ đọc nguồn
- [ ] Đồng bộ Scanner/ScanHandle và cache với pipeline pHash + SSIM
- [ ] `dupdit bench <thư_mục>`: tách thời gian đọc / giải mã / hash / so khớp; đo peak RSS
- [ ] Test bất biến "quét không ghi" trên bộ mẫu, cả khi dừng giữa chừng
- [x] `docs/BENCH.md`: số đo decode/hash đầu tiên

**Xong khi**: CLI chạy trọn trên bộ mẫu lớn (tự sinh vài nghìn ảnh), kết quả đúng, số đo ghi lại; so khớp 200.000 hash giả nhanh hơn mốc 18 giây của thử nghiệm sơ bộ.

## M2. Khung giao diện 🐧 (biên dịch) + 🪟 (thử)

- [x] `app`: cửa sổ egui, danh sách dòng **ảo hóa** với dữ liệu giả hàng chục nghìn nhóm, mỗi dòng nhiều cột ảnh, ô tick
- [ ] Thử gõ tiếng Việt Telex trong một ô nhập và hiển thị tên file có dấu (ADR-002 có thể đảo ở đây)
- [x] Dùng Segoe UI trên Windows; nếu không đọc được thì dùng fallback mặc định của egui
- [x] Hộp thoại chọn thư mục (`rfd`) và kéo thả thư mục

**Xong khi**: người dùng xác nhận trên Windows: cuộn mượt 50.000 dòng giả, gõ Telex và tên file có dấu hiển thị đúng. Nếu egui không đạt, ghi ADR và chuyển sang Slint hoặc Tauri **trước khi** làm M3.

## M3. Quét ngầm trong giao diện 🐧 + 🪟

- [ ] Luồng chuyển tiếp kết quả nhóm `ScanEvent` → hàng đợi UI, gom lô, `request_repaint` (hiện worker vẫn gửi toàn bộ nhóm sau matching)
- [x] Hủy quét hợp tác và trạng thái tiến độ trong worker/UI (PR #66; progress hiện có gồm giai đoạn tạo preview, không phải stream nhóm)
- [ ] Nhóm mới nối cuối không làm nhảy vị trí cuộn; bộ đếm "+N mới"; cập nhật nhóm có cột mới bên trái (bù `offset_x`, nhãn "mới")
- [ ] Thanh công cụ: bắt đầu/tạm dừng/dừng, tiến độ, dung lượng tiết kiệm được, ETA
- [ ] Sắp xếp dòng (dung lượng, ngày, vị trí) và công tắc "chèn trực tiếp"
- [ ] Cài đặt: dung lượng tối thiểu, pHash radius, SSIM threshold, thư mục bỏ qua, đường dẫn cache

**Xong khi**: quét một thư mục thật trên Windows, giao diện không đứng, nhóm hiện dần, cuộn không nhảy.

## M4. Hành động 🐧 (logic) + 🪟 (Windows)

- [x] `file_ops` core: Copy/Move/Trash/Delete có kiểm tra snapshot (file thường, size, mtime), không ghi đè tên đích; test trên thư mục tạm (PR #67)
- [x] GUI nối Copy/Move/Delete; Delete mặc định vào Thùng rác, có lựa chọn xóa vĩnh viễn và hộp xác nhận (PR #68)
- [ ] Hoàn thiện/kiểm tra `platform::windows`: Thùng rác, `SHOpenFolderAndSelectItems`, `ShellExecuteW`, đường dẫn dài `\\?\`
- [ ] Nút Open in folder / Open in app; hoàn thiện xác nhận số file/dung lượng và cảnh báo khi chọn trọn nhóm
- [ ] Cập nhật nhóm sau thao tác (Delete/Move rời nhóm; nhóm ≤ 1 ảnh biến mất; Copy không đổi nhóm); phát hiện file biến mất ngoài app
- [ ] "Chọn tất cả trừ cột trái"
- [ ] Xuất CSV từ giao diện

**Xong khi**: test tự động của `actions` xanh; người dùng thử trên Windows với thư mục thử: xóa vào Thùng rác, move, copy, trùng tên không ghi đè, file bị đổi giữa chừng thì bị bỏ qua và báo.

## M5. Phóng và cuộn 🪟

- [ ] `ThumbService` + LRU texture (hạn mức byte), ảnh tạm từ `gray256`
- [ ] `Ctrl`+cuộn phóng liên tục, `Alt`/`Shift`+cuộn ngang theo dòng, nút ◀ ▶, nút Detail/Large, `Ctrl+0`
- [ ] Giải mã lại nét khi phóng to (chờ ~150ms, hủy khi cuộn đi)
- [ ] Ghim cột trái (tùy chọn)

**Xong khi**: người dùng xác nhận phóng/cuộn mượt, ảnh phóng to nét, bộ nhớ không phình.

## M6. Phát hành 🪟

- [x] `release.yml`: tag `v*` → build Windows x64 portable, zip, `SHA256SUMS`, GitHub Release (PR #61; workflow chỉ chạy khi push tag, chưa có release tag được xác nhận)
- [x] README: hướng dẫn tải/sử dụng, cảnh báo SmartScreen, giới hạn hiện tại và quy trình release (PR #63)
- [ ] Quyết định repo public/private và giấy phép (hỏi người dùng)

**Xong khi**: gắn tag thử tạo ra release có `.exe` và checksum khớp.

## M7. Thử dữ liệu thật và hiệu chỉnh 🪟

- [ ] Chạy trên ổ thật (người dùng chạy, gửi lại số liệu/ảnh chụp): đường dẫn dài, file bị khóa, ổ ngoài, tên có dấu, Telex
- [ ] Hiệu chỉnh pHash radius, SSIM threshold và kích thước chuẩn hóa bằng dữ liệu thật; không thêm nhiều chế độ matching
- [ ] Nhãn "có thể là bản sửa đổi" cho nhóm nghi ngờ
- [ ] Xử lý các câu hỏi mở còn lại trong SPEC mục 9

**Xong khi**: người dùng quét trọn ổ `E:\` và hài lòng với độ chính xác và tốc độ.

## Ý tưởng [SAU] (chưa duyệt, không làm nếu chưa được yêu cầu)

Xem SPEC mục 9.
