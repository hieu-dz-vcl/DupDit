# Kiến trúc DupDit

Tài liệu này mô tả **thiết kế dự kiến**. Khi code lệch khỏi đây thì sửa tài liệu này trong cùng commit và ghi lý do vào `DECISIONS.md`. Tên kiểu dữ liệu và chữ ký hàm bên dưới là bản phác, được phép đổi khi code thật cần, miễn là giữ nguyên các **bất biến** (mục 9).

## 1. Cấu trúc repo

```
DupDit/
  Cargo.toml                  workspace, resolver = "2"
  CLAUDE.md                   hướng dẫn cho Claude, đọc đầu tiên
  docs/                       STATUS, ROADMAP, ARCHITECTURE, SPEC, DECISIONS
  crates/
    core/     (dupdit-core)   thư viện: toàn bộ logic, KHÔNG phụ thuộc GUI
    testkit/  (dupdit-testkit) thư viện: sinh ảnh mẫu và thư mục tạm cho test, bench
    cli/      (dupdit-cli)    bin `dupdit`: quét, xuất CSV, benchmark (dùng để test)
    app/      (dupdit-app)    bin `dupdit-app`: giao diện egui/eframe
  .github/workflows/          ci.yml (mọi push), release.yml (khi gắn tag)
```

Quy tắc phụ thuộc: `app` và `cli` phụ thuộc `core`; `core` không phụ thuộc `app`, `cli`, `testkit`; `testkit` chỉ là dev-dependency của `core` và `cli`. Mã chỉ chạy trên Windows nằm gọn trong `core/src/platform/` (và vài chỗ nhỏ trong `app`), phía sau trait để Linux dùng bản giả (stub) khi test.

## 2. Các module của `core`

| Module | Việc | Ghi chú |
|---|---|---|
| `config` | `ScanConfig`, hằng số mặc định, `HASH_VERSION` | Mọi ngưỡng ở đây |
| `walk` | Duyệt thư mục song song, lọc thư mục bỏ qua, chống lặp thư mục lồng nhau, không theo symlink/junction | Chỉ lấy metadata, chưa mở file |
| `fingerprint` | Tạo pHash từ ảnh đã chuẩn hóa | Dùng để tìm ứng viên phiên bản cùng ảnh |
| `decode` | Giải mã **theo luồng** ra ảnh xám 256×256, đọc kích thước, EXIF | Mục 5. Có ngân sách bộ nhớ |
| `hash` | Tạo pHash từ ảnh đã chuẩn hóa | Thuật toán cố định, đổi thì tăng `HASH_VERSION` |
| `cache` | SQLite: lưu/đọc kết quả mỗi file, khóa (đường dẫn, dung lượng, ngày sửa) | Mục 6 |
| `matcher` | Chỉ mục pHash tìm ứng viên; xác minh bằng SSIM | Mục 7 |
| `group` | `GroupStore`: gom nhóm có ảnh chuẩn, cập nhật gia tăng, phát sự kiện thay đổi | Mục 7 |
| `rank` | So sánh chất lượng: độ phân giải, dung lượng, EXIF, ngày sửa, đường dẫn | Một hàm `cmp_quality` duy nhất |
| `scan` | Điều phối pipeline, luồng, tạm dừng/tiếp tục/dừng, phát `ScanEvent` | Mục 4 |
| `actions` | Delete / Move / Copy: kiểm tra trước, thực hiện, nhật ký | Mục 8 |
| `platform` | Trait `Platform` + `windows.rs` + `stub.rs` | Thùng rác, mở Explorer, mở app, nhận diện HDD/SSD, đường dẫn dài |
| `export` | Xuất CSV, `skipped.txt` | |

## 3. Mô hình dữ liệu (kiểu chính)

```rust
pub struct FileId(pub u64);            // khóa trong cache (rowid)
pub struct GroupId(pub u64);           // tăng dần trong một lần quét

pub struct FileInfo {
    pub id: FileId, pub path: PathBuf, pub size: u64, pub mtime: SystemTime,
    pub width: u32, pub height: u32,   // đã hoán đổi theo EXIF Orientation 5..=8
    pub has_exif: bool, pub ext: String,
}

pub enum MatchKind { Reference, SameSourceVariant }

pub struct Member { pub file: FileId, pub kind: MatchKind, pub phash_distance: Option<u32>, pub ssim: Option<f32> }

pub struct Group {
    pub id: GroupId,
    pub members: Vec<Member>,          // đã sắp theo rank; members[0] là ảnh chuẩn
}

pub enum ScanEvent {
    Progress(Progress),                // đã duyệt/đã hash/số nhóm/dung lượng tiết kiệm/ETA
    GroupAdded(Group),
    GroupChanged { id: GroupId, group: Group },   // thêm/bớt thành viên, đổi ảnh chuẩn
    GroupRemoved(GroupId),             // còn ≤ 1 ảnh
    Skipped { path: PathBuf, reason: String },
    Finished(Summary),
}
```

`MatchKind` tính **so với ảnh chuẩn của nhóm**. Mọi thành viên phải vượt qua SSIM verifier trực tiếp với ảnh chuẩn.

## 4. Pipeline quét và luồng chạy

```
 walk ──► decode + normalize ──► pHash + normalized pixels ──► cache writer ──► pHash candidates ──► SSIM verify ──► group ──► ScanEvent ──► UI/CLI
```

Các điểm thiết kế:

1. **Walk** liệt kê toàn bộ file ứng viên chỉ bằng metadata (nhanh), lọc theo đuôi, dung lượng tối thiểu, thư mục bỏ qua. Kết quả là danh sách file chờ xử lý, **xen kẽ giữa các thư mục gốc** (round-robin) để bản trùng ở thư mục xa gặp nhau sớm.
2. **Decode + normalize**: mỗi file đọc một lần, áp dụng EXIF Orientation và chuẩn hóa pixel/không gian màu. Tạo pHash cùng dữ liệu cần cho SSIM; ghi vào cache. File đã có trong cache (cùng đường dẫn, dung lượng, ngày sửa, `HASH_VERSION`) thì bỏ qua bước này.
3. **Matcher/Group** chạy trong **một luồng riêng sở hữu `GroupStore`**. Scanner gom tối đa 32 kết quả đã hash rồi gọi `upsert_many` một lần; nhờ đó các lần dựng lại nhóm chuẩn và so sánh snapshot để phát `ScanEvent` được khấu hao theo lô. Lô cuối được flush trước `Finished`; bộ đệm lô giới hạn số ảnh xám đang chờ ở mức nhỏ, cố định. Một luồng duy nhất giữ nhóm nhất quán, không cần khóa.
4. **Kênh** có giới hạn (bounded, crossbeam-channel) để chặn bộ nhớ phình khi một tầng chậm. Ghi cache theo lô (mỗi khoảng 50 file một transaction).
5. **Điều khiển**: tạm dừng, tiếp tục, dừng qua `ScanHandle`. Dùng cờ nguyên tử (hủy) và `Condvar` (tạm dừng); mọi tầng kiểm tra cờ giữa các file. Dừng đột ngột (kill) vẫn an toàn vì cache commit theo lô: chạy lại sẽ tiếp tục từ cache.
6. **HDD hay SSD** (qua `Platform::is_ssd`): HDD dùng 1 đến 2 luồng đọc, đọc theo thứ tự đường dẫn; SSD dùng nhiều luồng. Pool I/O và pool CPU tách riêng (rayon pool riêng cho hash). Người dùng ghi đè được bằng `ScanConfig`.
7. **Ngân sách bộ nhớ**: một bộ đếm dùng chung (semaphore theo byte) mà mọi bộ giải mã phải xin trước khi cấp bộ đệm lớn. Nếu một yêu cầu vượt ngân sách thì nó chờ các yêu cầu khác giải phóng bộ nhớ rồi chạy một mình. Hiện vẫn có chốt an toàn 2 GiB cho từng bộ đệm lớn do thư viện giải mã cấp phát; ảnh cần một bộ đệm đơn lớn hơn mức này sẽ được ghi vào skipped, không cố cấp phát vô hạn. Đây là giới hạn an toàn theo bộ đệm, không phải giới hạn kích thước ảnh chung.

API mức cao:

```rust
pub struct ScanConfig { /* roots, min_short_side=200, min_bytes=10*1024, excluded_dirs,
                           phash_radius, ssim_threshold, normalized_size,
                           cache_path, io_threads, cpu_threads, mem_budget_bytes */ }
pub struct ScanHandle { pub events: Receiver<ScanEvent> /* + pause/resume/stop/join */ }
impl Scanner { pub fn start(cfg: ScanConfig, platform: Arc<dyn Platform>) -> Result<ScanHandle>; }
```

## 5. Giải mã và chuẩn hóa ảnh (`decode`)

Mục tiêu của `decode` là trả về metadata ảnh, biểu diễn phù hợp để tạo pHash và dữ liệu pixel chuẩn hóa phục vụ SSIM. Không được ép méo tỷ lệ khung hình ở bước xác minh SSIM; cách tạo đầu vào pHash và cách chuẩn hóa cặp ảnh cho SSIM phải được thiết kế/benchmark riêng.

- **Chọn bộ giải mã theo magic bytes**, không theo đuôi file.
- Giải mã theo luồng hoặc thu nhỏ sớm khi decoder hỗ trợ để kiểm soát RAM. Giữ tỷ lệ khung hình cho dữ liệu SSIM; pHash có thể dùng một biểu diễn chuẩn hóa riêng. Không chốt kích thước/letterbox/resampling trước benchmark.
- **Ảnh xám**: RGB → xám bằng trọng số Rec.601 (`0.299R + 0.587G + 0.114B`) trên giá trị 8-bit; 16-bit dịch phải 8 bit; kênh alpha ghép lên nền trắng trước khi chuyển xám khi tạo pHash/SSIM input.
- **EXIF Orientation** áp dụng lên **ma trận 256×256 đã thu nhỏ** (lật hoặc chuyển vị), không phải lên ảnh nguồn. Cách này đúng vì trung bình theo vùng giao hoán với lật/chuyển vị, và rẻ hơn nhiều. Với Orientation 5 đến 8 thì hoán đổi `width` và `height` lưu lại.
- **JPEG**: dùng `jpeg-decoder` (Rust thuần), chọn IDCT 1/2, 1/4 hoặc 1/8 sao cho cạnh ngắn sau giải mã vẫn ≥ 256 nếu kích thước nguồn cho phép, rồi thu nhỏ nốt về 256×256. Không giải mã JPEG thành ảnh RGB toàn kích thước trước khi thu nhỏ. CMYK/YCCK được chuyển sang RGB rồi xám; JPEG xám 16-bit/lossless hiện báo bỏ qua. Cần kiểm tra thêm bộ ảnh CMYK/YCCK thực tế và mức dùng RAM của JPEG progressive lớn.
- **PNG**: crate `png`, đọc từng dòng. PNG xen kẽ (Adam7) không đọc từng dòng được: xử lý theo ngân sách bộ nhớ như định dạng không theo luồng. Mọi bộ đệm lớn được xin ngân sách trước; cấp phát thất bại được chuyển thành lỗi skipped.
- **TIFF** (kể cả BigTIFF, 16-bit, nén LZW/Deflate/PackBits/CCITT nếu crate hỗ trợ): crate `tiff`. Strip được giải mã thành một buffer gốc rồi chuyển từng hàng xám trực tiếp vào resizer; không tạo thêm buffer xám cao bằng cả strip. Tile dùng buffer cho một hàng tile để ghép các tile ngang. Một strip gốc vẫn cần nằm trong chốt 2 GiB; planar-separated hiện báo unsupported.
- **WebP, BMP**: crate `image`, hiện giải mã toàn khung nên xin ngân sách theo kích thước ảnh. **AVIF chưa bật**; cần quyết định bộ giải mã AV1 và ảnh hưởng build Windows trong ADR-011.
- **EXIF**: `kamadak-exif`. `has_exif` = có Make (271), Model (272) hoặc DateTimeOriginal (36867); DateTimeOriginal đọc ở Exif sub-IFD (0x8769).
- Mọi lỗi giải mã (hỏng, định dạng lạ, hết ngân sách không cứu được) trả `Err` có lý do; `scan` ghi vào `skipped.txt` và phát `Skipped`, **không dừng quét**.

## 6. Cache SQLite (`cache`)

Một file `dupdit-cache.db` cạnh `.exe` (chỉnh được). Bật WAL, `synchronous = NORMAL`. Một luồng ghi duy nhất, ghi theo lô.

```sql
CREATE TABLE meta   (key TEXT PRIMARY KEY, value TEXT);     -- schema_version, hash_version
CREATE TABLE files (
  id INTEGER PRIMARY KEY,
  path BLOB NOT NULL,            -- OsStr::as_encoded_bytes(), xem ghi chú
  size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
  width INTEGER, height INTEGER, has_exif INTEGER, ext TEXT,
  phash BLOB,                               -- perceptual fingerprint
  normalized_image BLOB,                  -- dữ liệu chuẩn hóa phục vụ SSIM, nén
  UNIQUE (path, size, mtime_ns)
);
CREATE TABLE skipped (path BLOB PRIMARY KEY, reason TEXT, at INTEGER);
CREATE TABLE action_log (id INTEGER PRIMARY KEY, at INTEGER, op TEXT, src BLOB, dst BLOB, size INTEGER, mtime_ns INTEGER, result TEXT);
```

- `meta.hash_version` khác `HASH_VERSION` của code thì **bỏ toàn bộ** các cột hash và quét lại.
- **Rủi ro đã biết**: dung lượng `gray256`. 40.000 ảnh × vài chục KB sau nén có thể tới vài GB. Việc đầu tiên khi có `decode` là **đo kích thước thật** trên bộ mẫu rồi quyết định (xem ROADMAP M1c). Phương án nếu quá lớn: tách `gray256` sang file DB riêng, hoặc chỉ giữ cho ảnh đã có ứng viên.
- **Đường dẫn**: lưu BLOB để không mất ký tự lạ trên Windows. Cache chỉ có nghĩa trên cùng hệ điều hành, đã được chấp nhận.
- Ảnh trong cache nhưng file đã biến mất hoặc đổi: bị loại ở lần quét sau (so với danh sách walk), không xóa vội khỏi DB.

## 7. So khớp và gom nhóm (`matcher`, `group`)

**Mục tiêu:** nhận ra các phiên bản của cùng một ảnh sau nén, resize/giảm độ phân giải và chuyển đổi định dạng. Không xây dựng luồng tìm file trùng 100% theo byte.

**Tìm ứng viên bằng pHash**
- Tạo pHash từ ảnh đã giải mã, áp dụng EXIF Orientation và chuẩn hóa nhất quán.
- Dùng Hamming distance trên pHash để lấy ứng viên.
- Chỉ mục phải có kiểm thử candidate recall so với vét cạn trên cùng tập dữ liệu. Không dùng cách chia bucket/band không chứng minh được recall.
- Bán kính pHash là tham số cấu hình; chưa chốt cho tới khi benchmark trên dữ liệu gán nhãn.

**Xác minh bằng SSIM**
- Chuẩn hóa hai ảnh về cùng kích thước và cách biểu diễn trước khi tính SSIM.
- SSIM là cổng xác minh sau candidate retrieval.
- Cách resize, kích thước chuẩn hóa, phạm vi màu và ngưỡng SSIM phải được đánh giá trên positive pairs và hard negatives.
- Không chốt một con số SSIM theo cảm tính. Lưu cấu hình và phiên bản thuật toán vào cache/versioning.

**Gom nhóm**
1. Với ảnh mới, lấy ứng viên theo pHash.
2. Xác minh từng ứng viên trực tiếp với ảnh chuẩn bằng SSIM.
3. Nếu khớp nhiều nhóm, chọn theo điểm SSIM cao nhất; tie-break ổn định.
4. Nếu ảnh mới có chất lượng cao hơn ảnh chuẩn: đổi ảnh chuẩn và xác minh lại mọi thành viên cũ; ai không còn khớp thì tách ra.
5. Không ghép bắc cầu. Mọi thành viên trong nhóm phải khớp trực tiếp ảnh chuẩn.
6. Kết quả gia tăng phải tương đương `group_batch`; giữ test bất biến nhóm hiện có.

`rank::cmp_quality(a, b)`: độ phân giải (w·h) giảm dần, dung lượng giảm dần, có EXIF trước, ngày sửa, đường dẫn. Đây là thứ tự hiển thị/chọn ảnh chuẩn, không phải tín hiệu kết luận hai ảnh cùng nguồn.

## 8. Xử lý file (`actions`)

```rust
pub enum Op { Delete { permanent: bool }, Move { dest: PathBuf }, Copy { dest: PathBuf } }
pub struct Target { pub path: PathBuf, pub size: u64, pub mtime: SystemTime }  // trạng thái đã thấy lúc quét
pub enum Outcome { Done, SkippedChanged, SkippedMissing, Failed(String) }
pub fn execute(op: &Op, targets: &[Target], platform: &dyn Platform, log: &mut dyn ActionLog) -> Vec<Outcome>;
```

Với **mỗi** target: (1) kiểm tra tồn tại, dung lượng, ngày sửa khớp `Target`; không khớp thì `SkippedChanged`/`SkippedMissing`, không làm gì. (2) Thực hiện: Delete gọi `platform.trash` (hoặc xóa vĩnh viễn nếu `permanent`); Move/Copy tạo tên đích không trùng (`ten (2).ext`), ghi **qua file tạm rồi đổi tên** để không để lại file ghi dở, không bao giờ mở đích bằng chế độ ghi đè. Move khác ổ = copy + kiểm tra + xóa nguồn. (3) Ghi `action_log`. Sau cùng giao diện cập nhật nhóm theo các `Outcome::Done`.

## 9. Bất biến (test phải bảo vệ)

1. **Quét không ghi**: sha256 và ngày sửa của mọi file trong thư mục quét không đổi sau khi quét.
2. **Không ghép bắc cầu**: mọi thành viên của nhóm đều `verify` đúng với ảnh chuẩn của nhóm.
3. **Ảnh chuẩn tốt nhất**: không thành viên nào có `cmp_quality` tốt hơn ảnh chuẩn.
4. **Mỗi file nằm tối đa trong một nhóm**; nhóm có ≥ 2 file.
5. **Kết quả không phụ thuộc thứ tự** đến của ảnh (so với `group_batch`) và không phụ thuộc việc có dừng/chạy lại hay không.
6. **Không ghi đè** khi Move/Copy; **không đụng** file đã đổi so với lúc quét.
7. Quét **không đứng giao diện**: UI nhận sự kiện qua kênh, không chờ luồng quét.

## 10. Giao diện (`app`, egui/eframe)

- **Luồng sự kiện**: một luồng chuyển tiếp nhận `ScanEvent` từ `ScanHandle`, gom lô (khoảng 100 nhóm hoặc 50ms), đẩy vào hàng đợi cho `App::update` và gọi `ctx.request_repaint()`. `update` rút hàng đợi, cập nhật `Vec<GroupRow>`; không bao giờ chặn.
- **Trạng thái chính**: `groups`, `view_order` (thứ tự sau sắp xếp/lọc), `selection: HashSet<FileId>`, `zoom`, `row_scroll_x: HashMap<GroupId, f32>`, cài đặt, trạng thái quét. Chọn (tick) lưu theo `FileId`, không theo chỉ số dòng, để sắp xếp lại hay thêm nhóm không làm lệch.
- **Ảo hóa**: các dòng cùng chiều cao ở một mức zoom nên dùng `ScrollArea::vertical().show_rows`; trong mỗi dòng chỉ vẽ các cột giao với khung nhìn ngang (cuộn ngang tự quản: `offset_x` lưu theo `GroupId`).
- **Cuộn**: cuộn thường = dọc; `Ctrl`+cuộn = `zoom` (chặn cuộn dọc); `Alt`+cuộn (và `Shift`+cuộn, con lăn nghiêng) = `offset_x` của dòng đang trỏ chuột. Khi nhóm nhận cột mới ở bên trái, `offset_x += độ rộng cột mới` để ảnh đang xem đứng yên (SPEC 5.2). Nhóm mới luôn nối cuối `view_order`, không làm nhảy `offset_y`.
- **Ảnh thu nhỏ**: dịch vụ `ThumbService` có pool luồng nền, hàng đợi ưu tiên theo mức nhìn thấy, hủy được khi cuộn đi (chờ ~150ms sau lần cuộn cuối mới giải mã lại độ nét cao). Lưu kết quả trong LRU texture với hạn mức byte (mặc định ~512MB). **Ảnh tạm tức thì** lấy từ `gray256` trong cache (kéo giãn) trong lúc chờ giải mã ảnh màu.
- **Tiếng Việt**: gõ Telex qua IME của Windows (winit/egui) và hiển thị tên file có dấu **phải thử sớm trên Windows** (M2). Nạp font hệ thống (Segoe UI) làm font dự phòng cho ký tự mà font mặc định của egui thiếu.
- **Hành động**: nút Delete/Move/Copy gom `selection` thành `Vec<Target>` (lấy size/mtime lúc quét), gọi `actions::execute` trên luồng nền, rồi áp kết quả vào `groups`. Hộp xác nhận ghi số file và tổng dung lượng.
- `platform` cung cấp cho app: `reveal(path)` (SHOpenFolderAndSelectItems), `open(path)` (ShellExecuteW), `trash`, hộp thoại chọn thư mục (`rfd`).

## 11. Kiểm thử và hiệu năng

- **Đơn vị**: `hash`, `rank`, `verify`, giải mã từng định dạng (golden nhỏ).
- **Thuộc tính** (`proptest`): popcount/hamming; các bất biến mục 9 trên ảnh ngẫu nhiên; `group` gia tăng so với `group_batch`.
- **Tích hợp trên `testkit`**: sinh đủ các trường hợp bảng nghiệm thu trong SPEC mục 8 vào thư mục tạm; chạy quét; kiểm tra nhóm và thứ tự cột; kiểm tra bất biến "quét không ghi"; dừng/chạy lại (giết tiến trình ở nhiều thời điểm); tên file có dấu, nháy đơn/kép, `&`.
- **Phá hủy**: `actions` chỉ test trong thư mục tạm của `testkit`; có kiểm tra cứng chặn mọi đường dẫn không nằm dưới thư mục tạm trong build test.
- **Benchmark**: `dupdit bench <thư_mục>` in riêng thời gian đọc đĩa, giải mã, hash, so khớp; ghi kết quả vào `docs/BENCH.md` mỗi khi đổi thuật toán lớn.
- **CI** (GitHub Actions): `ci.yml` chạy trên `ubuntu-latest` (fmt, clippy `-D warnings`, test) và `windows-latest` (build, test, **tải lên `dupdit-app.exe` làm artifact** để người dùng thử mà không cần tag); `release.yml` chạy khi gắn tag `v*`: build release, nén zip, sinh `SHA256SUMS`, đính vào GitHub Release.
