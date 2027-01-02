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
- [x] Pipeline sản phẩm dùng pHash candidate + SSIM verifier trong `version_match`; ngưỡng vẫn provisional, chờ benchmark dữ liệu thật.
- [x] Pipeline version matcher gom nhóm trực tiếp theo ảnh chuẩn, không ghép bắc cầu; CLI và GUI đều gọi pipeline này.
- [x] Không còn chế độ exact/SamePixels riêng trong luồng matching sản phẩm. Cụm byte-identical nội bộ chỉ là tối ưu xử lý; không mở rộng các tiện ích exact/dHash legacy.
- [x] Bộ test positive tổng hợp: nén JPEG nhiều mức, resize nhiều tỷ lệ, JPG/PNG/WebP/BMP chuyển đổi (`crates/core/tests/version_match.rs`, chỉ kiểm cơ chế, không phải benchmark).
- [x] Sáu cặp hard-negative tổng hợp khác nội dung nhưng dùng chung bố cục/palette/texture; chỉ kiểm cơ chế, không phải benchmark dữ liệu thật và không dùng để chốt ngưỡng.
- [ ] Bổ sung positive variants từ luồng thực tế: ảnh chụp gốc → upload/download mạng xã hội → bản nén/resize/đổi định dạng; lưu riêng dữ liệu private, chia held-out theo ảnh nguồn. Crop/watermark/chữ lớn/chỉnh màu vẫn ngoài phạm vi ADR-020.
- [ ] Báo candidate recall, final recall, hard-negative FPR, candidate volume, thời gian và RAM; đánh giá trên held-out test.

**Xong khi**: tìm được các biến thể thuộc phạm vi mà không ghép hard negatives; kết quả có số liệu benchmark lặp lại được. Không chấp nhận chỉ vì unit tests xanh.

### M1f. `Scanner`, CLI, benchmark
- [x] `dupdit exact`: kiểm tra thư mục đầu vào, in nhóm exact, dung lượng thu hồi và lý do bỏ qua
- [x] `dupdit bench` bước đầu: đo riêng duyệt thư mục và băm/gom nhóm exact; không ghi file nguồn
- [x] `scan`: ghép pipeline mục 4, `ScanHandle` (sự kiện, tạm dừng/tiếp tục/dừng), nhận diện HDD/SSD qua `Platform`
- [x] `dupdit scan <thư_mục...> [--csv <file.csv>]`: chạy pHash + SSIM, in nhóm và xuất CSV không ghi đè.
- [ ] `dupdit bench <thư_mục>`: tách thời gian đọc / giải mã / hash / so khớp trên pipeline ADR-020; đo peak RSS. Hiện bench vẫn đo exact/dHash legacy, chưa đạt.
- [x] Test bất biến "quét không ghi" bao phủ hai biên 200 MiB: đúng 200 MiB được nhận; 200 MiB + 1 byte bị loại trước decode/hash. Dùng sparse file để không ghi 200 MiB dữ liệu thật.
- [x] `docs/BENCH.md`: số đo decode/hash đầu tiên

**Xong khi**: CLI chạy trọn trên bộ mẫu lớn (tự sinh vài nghìn ảnh), kết quả đúng, số đo ghi lại; so khớp 200.000 hash giả nhanh hơn mốc 18 giây của thử nghiệm sơ bộ.

## M1g. Đánh giá chất lượng phiên bản (sau matching) 🐧

Mục tiêu: trong một nhóm đã xác định là cùng ảnh nguồn, đề xuất bản giữ lại tốt hơn. Đây là nhiệm vụ riêng với matching; không dùng pHash/SSIM similarity score làm quality score.

- [ ] Reverse-engineer Photodedupe: thuật toán matching, gom nhóm, lựa chọn phiên bản, giới hạn quy mô, hành vi với ảnh cùng độ phân giải nhưng khác mức nén; ghi kết quả và license, không sao chép code khi chưa rà license.
- [ ] Đối chiếu Czkawka/Krokiet, DupeGem và imagededup ở đúng phần có thể học: decoder/hash/cache, hiệu năng Windows và phương pháp benchmark.
- [ ] Xây dựng bộ cặp cùng ảnh nguồn có thứ tự chất lượng được xác nhận: ảnh gốc và bản tải lại qua nền tảng xã hội, gồm cả cặp cùng độ phân giải nhưng khác mức nén/độ nét.
- [ ] Nghiên cứu tín hiệu chất lượng: độ phân giải hữu dụng, độ sắc nét/chi tiết, artifact nén và thông tin mã hóa; dung lượng/định dạng/EXIF chỉ là tín hiệu phụ.
- [ ] Định nghĩa protocol đánh giá pairwise accuracy và top-1 ranking accuracy; chia held-out theo ảnh nguồn.
- [ ] Chỉ sau khi protocol và dữ liệu đủ tin cậy mới đề xuất công thức/weight/threshold; khi chưa chắc chắn, UI phải để người dùng tự so sánh. Không tự động xóa.

**Xong khi**: có báo cáo đối chiếu Photodedupe và benchmark quality ranking lặp lại được; kết luận rõ giới hạn và các trường hợp không thể tự tin chọn bản tốt nhất. Chưa yêu cầu triển khai thuật toán quality scoring trong milestone này.

## M2. Khung giao diện 🐧 (biên dịch) + 🪟 (thử)

- [x] `app`: cửa sổ egui, danh sách dòng **ảo hóa** với dữ liệu giả hàng chục nghìn nhóm, mỗi dòng nhiều cột ảnh, ô tick
- [ ] Thử Telex/IME trong ô đường dẫn và xác nhận tên file có dấu hiển thị đúng trên Windows.
- [x] Dùng Segoe UI trên Windows; nếu không đọc được thì dùng fallback mặc định của egui
- [x] Hộp thoại chọn thư mục (`rfd`) và kéo thả thư mục

**Xong khi**: người dùng xác nhận trên Windows: cuộn mượt 50.000 dòng giả, gõ Telex và tên file có dấu hiển thị đúng. Nếu egui không đạt, ghi ADR và chuyển sang Slint hoặc Tauri **trước khi** làm M3.

## M3. Quét ngầm trong giao diện 🐧 + 🪟

- [x] Worker GUI gửi trạng thái tiến độ theo giai đoạn; có hủy hợp tác. (Không phải live streaming kết quả.)
- [ ] Nhóm mới nối cuối không làm nhảy vị trí cuộn; bộ đếm "+N mới"; cập nhật nhóm có cột mới bên trái (bù `offset_x`, nhãn "mới")
- [x] Bắt đầu quét, hủy quét, tiến độ, tổng kết nhóm và dung lượng thu hồi. [ ] Tạm dừng/tiếp tục và ETA.
- [ ] Sắp xếp dòng (dung lượng, ngày, vị trí) và công tắc "chèn trực tiếp"
- [ ] Cài đặt: dung lượng tối thiểu, pHash radius, SSIM threshold, thư mục bỏ qua, đường dẫn cache

**Xong khi**: quét một thư mục thật trên Windows, giao diện không đứng, nhóm hiện dần, cuộn không nhảy.

## M4. Hành động 🐧 (logic) + 🪟 (Windows)

- [x] Core có Copy/Move/Trash/permanent Delete, kiểm tra snapshot size/mtime và xử lý lỗi theo từng file; tiếp tục rà nghiệm thu trên thư mục tạm.
- [ ] `platform::windows`: Thùng rác, `SHOpenFolderAndSelectItems`, `ShellExecuteW`, đường dẫn dài `\\?\`
- [x] GUI có Delete/Move/Copy selected và hộp xác nhận; [ ] Open in folder / Open in app và xác nhận theo tổng dung lượng.
- [x] GUI cập nhật nhóm sau Delete/Move; Copy giữ nguyên nhóm. [ ] Theo dõi file bị xóa bên ngoài app.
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

- [x] `release.yml`: tag `v*` → build Windows, zip, SHA256SUMS và tạo GitHub Release (chưa xác nhận một tag phát hành thực tế).
- [x] README có hướng dẫn build/chạy, CLI và giới hạn hiện tại; [ ] bổ sung hướng dẫn tải và SmartScreen sau khi có release ổn định.
- [ ] Quyết định repo public/private và giấy phép (hỏi người dùng)

**Xong khi**: gắn tag thử tạo ra release có `.exe` và checksum khớp.

## M7. Thử dữ liệu thật và hiệu chỉnh 🪟

- [ ] Chạy trên ổ thật (người dùng chạy, gửi lại số liệu/ảnh chụp): đường dẫn dài, file bị khóa, ổ ngoài, tên có dấu, Telex
- [ ] Hiệu chỉnh pHash radius, SSIM threshold và kích thước chuẩn hóa bằng dữ liệu thật; không thêm nhiều chế độ matching
- [ ] Đánh giá quality ranking trên held-out pairs có nhãn; không mặc định bản độ phân giải/dung lượng cao nhất là tốt nhất
- [ ] Xác nhận UX: đề xuất bản tốt hơn, hiển thị trường hợp không chắc chắn và để người dùng duyệt trước thao tác
- [ ] Xử lý các câu hỏi mở còn lại trong SPEC mục 9

**Xong khi**: matching đạt precision/recall chấp nhận được trên ảnh thực tế; quality ranking có số liệu held-out đủ tin cậy; người dùng quét thư viện thật và hài lòng với độ chính xác, tốc độ và lựa chọn bản nên giữ.

## Ý tưởng [SAU] (chưa duyệt, không làm nếu chưa được yêu cầu)

Xem SPEC mục 9.


## Quyết định sản phẩm đang chờ chủ repo

- Ảnh đổi màu (hoán vị kênh RGB) hiện có thể bị gom cùng ảnh gốc do SSIM chỉ chạy ảnh xám; cần chốt hành vi.
- Chỉ bật `supports_trash() = true` sau khi chạy tay `docs/WINDOWS-UI-CHECKLIST.md` trên Windows 10/11.
- Chốt có hỗ trợ AVIF trên CI Windows hay không.
- Chốt khôi phục hay bỏ hẳn `00_QUY_TAC.md`, `01_CONG_VIEC.md`, `02_BAN_GIAO.md` trên `main`.
