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
| `exact` | Gom theo dung lượng rồi hash toàn file (blake3) cho nhóm có ≥ 2 file | Không giải mã. Ra nhóm "giống hệt" đầu tiên |
| `decode` | Giải mã **theo luồng** ra ảnh xám 256×256, đọc kích thước, EXIF | Mục 5. Có ngân sách bộ nhớ |
| `hash` | Từ ảnh xám 256×256 suy ra dHash 64 bit, dHash 256 bit | Thuật toán cố định, đổi thì tăng `HASH_VERSION` |
| `cache` | SQLite: lưu/đọc kết quả mỗi file, khóa (đường dẫn, dung lượng, ngày sửa) | Mục 6 |
| `matcher` | Chỉ mục dHash64, tìm ứng viên (vét cạn popcount), `verify` 3 bước | Mục 7 |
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

pub enum MatchKind { Reference, Exact, SamePixels, Near }

pub struct Member { pub file: FileId, pub kind: MatchKind, pub dist64: Option<u32> }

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

`MatchKind` tính **so với ảnh chuẩn của nhóm**. `SamePixels` chỉ gán khi đã xác nhận pixel bằng nhau (mục 4.4 của SPEC, làm sau cùng và chỉ cho nhóm đã gắn cờ).

## 4. Pipeline quét và luồng chạy

```
 walk ──► exact (size → blake3) ──► emit nhóm "giống hệt" sớm
   │
   └────► decode+hash (pool I/O + pool CPU) ──► cache writer ──► matcher/group ──► ScanEvent ──► UI/CLI
```

Các điểm thiết kế:

1. **Walk** liệt kê toàn bộ file ứng viên chỉ bằng metadata (nhanh), lọc theo đuôi, dung lượng tối thiểu, thư mục bỏ qua. Kết quả là danh sách file chờ xử lý, **xen kẽ giữa các thư mục gốc** (round-robin) để bản trùng ở thư mục xa gặp nhau sớm.
2. **Exact** chạy trước: file có dung lượng trùng với file khác thì hash toàn file; trùng hash thành nhóm `Exact` và phát ngay, chưa cần giải mã. (Tối ưu về sau: hash luôn trong lúc đọc để giải mã, chỉ làm khi đo thấy đọc đĩa hai lần là nút thắt.)
3. **Decode+hash**: mỗi file đọc một lần ra `Gray256` + metadata; suy ra dHash64, dHash256; ghi vào cache. File đã có trong cache (cùng đường dẫn, dung lượng, ngày sửa, `HASH_VERSION`) thì bỏ qua bước này.
4. **Matcher/Group** chạy trong **một luồng riêng sở hữu `GroupStore`**, nhận từng ảnh đã hash qua kênh, cập nhật nhóm gia tăng (mục 7) và phát `ScanEvent`. Một luồng duy nhất giữ nhóm nhất quán, không cần khóa.
5. **Kênh** có giới hạn (bounded, crossbeam-channel) để chặn bộ nhớ phình khi một tầng chậm. Ghi cache theo lô (mỗi khoảng 50 file một transaction).
6. **Điều khiển**: tạm dừng, tiếp tục, dừng qua `ScanHandle`. Dùng cờ nguyên tử (hủy) và `Condvar` (tạm dừng); mọi tầng kiểm tra cờ giữa các file. Dừng đột ngột (kill) vẫn an toàn vì cache commit theo lô: chạy lại sẽ tiếp tục từ cache.
7. **HDD hay SSD** (qua `Platform::is_ssd`): HDD dùng 1 đến 2 luồng đọc, đọc theo thứ tự đường dẫn; SSD dùng nhiều luồng. Pool I/O và pool CPU tách riêng (rayon pool riêng cho hash). Người dùng ghi đè được bằng `ScanConfig`.
8. **Ngân sách bộ nhớ**: một bộ đếm dùng chung (semaphore theo byte) mà mọi bộ giải mã phải xin trước khi cấp bộ đệm lớn. Nếu một yêu cầu vượt ngân sách thì nó chờ các yêu cầu khác giải phóng bộ nhớ rồi chạy một mình. Hiện vẫn có chốt an toàn 2 GiB cho từng bộ đệm lớn do thư viện giải mã cấp phát; ảnh cần một bộ đệm đơn lớn hơn mức này sẽ được ghi vào skipped, không cố cấp phát vô hạn. Đây là giới hạn an toàn theo bộ đệm, không phải giới hạn kích thước ảnh chung.

API mức cao:

```rust
pub struct ScanConfig { /* roots, min_short_side=200, min_bytes=10*1024, excluded_dirs,
                           max_dist=10, ratio_tol=0.02, dist256_mult=4, block_max=8.5,
                           cache_path, io_threads, cpu_threads, mem_budget_bytes */ }
pub struct ScanHandle { pub events: Receiver<ScanEvent> /* + pause/resume/stop/join */ }
impl Scanner { pub fn start(cfg: ScanConfig, platform: Arc<dyn Platform>) -> Result<ScanHandle>; }
```

## 5. Giải mã ra ảnh xám 256×256 (`decode`)

**Giới hạn bắt buộc:** chỉ nhận file ảnh có kích thước không quá `MAX_IMAGE_FILE_BYTES` (200 MiB). `walk_roots` loại file quá giới hạn trước exact hashing; `decode_file` kiểm tra lại metadata để bảo vệ caller trực tiếp. File vượt giới hạn được ghi `SkippedFile` với lý do, sau đó append vào `skipped.txt` ở vị trí log của CLI/app. Không đặt giới hạn megapixel riêng. Không mở rộng decoder streaming/BigTIFF đặc biệt chỉ để xử lý file nhiều GB.

Mục tiêu duy nhất của `decode` cho mỗi file: trả về `{ width, height, orientation, has_exif, gray256: [u8; 65536] }` mà **không giữ cả ảnh trong bộ nhớ** khi có thể tránh.

- **Chọn bộ giải mã theo magic bytes**, không theo đuôi file.
- **Thu nhỏ bằng trung bình theo vùng (box/area average)** về đúng 256×256, **không giữ tỉ lệ khung hình** (khớp thuật toán dHash trong SPEC). Thực hiện **theo luồng**: duy trì 256 bộ cộng dồn theo chiều dọc, mỗi dòng nguồn đọc xong được cộng vào các hàng đích theo trọng số phần giao, rồi bỏ dòng đó.
- **Ảnh xám**: RGB → xám bằng trọng số Rec.601 (`0.299R + 0.587G + 0.114B`) trên giá trị 8-bit; 16-bit dịch phải 8 bit; kênh alpha ghép lên nền trắng trước khi chuyển xám.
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
  dhash64 INTEGER, dhash256 BLOB,          -- 8 byte, 32 byte
  gray256 BLOB,                            -- nén (zstd), 65536 byte khi giải nén
  full_hash BLOB,                          -- blake3, NULL nếu chưa cần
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

**Chỉ mục**: `Vec<u64>` dHash64 và các mảng song song (id, kích thước, hạng). Tìm ứng viên cho một ảnh mới = quét vét cạn mảng, đếm `popcount(a ^ b) ≤ max_dist`. Với 40.000 đến 200.000 ảnh việc này chỉ tốn micro giây đến vài trăm micro giây mỗi ảnh. Multi-index hashing chỉ làm khi benchmark chứng minh cần (ADR-005).

**Xác minh** `verify(ref, cand) -> bool`, phải qua cả ba:
1. Tỉ lệ khung hình: `|w1·h2 − w2·h1| ≤ ratio_tol · w1·h2`.
2. `hamming(dhash256) ≤ dist256_mult · max_dist`.
3. Trên hai `gray256`, chia 64×64 khối 4×4; với mỗi khối lấy trung bình `|a − b|`; **khối lớn nhất ≤ block_max**.

`verify` là hàm thuần, chạy được trong test không cần đĩa, và là nơi duy nhất quyết định "trùng".

**Gom nhóm gia tăng** (khi ảnh `X` mới có hash):
1. Lấy ứng viên (cả ảnh chuẩn của các nhóm lẫn ảnh lẻ chưa vào nhóm).
2. Với mỗi nhóm có ảnh chuẩn `R` là ứng viên: nếu `verify(R, X)` thì `X` có thể vào nhóm đó. Nếu `X` khớp nhiều nhóm, chọn nhóm có khoảng cách dHash nhỏ nhất, hòa thì nhóm có ảnh chuẩn tốt hơn (**khả năng cần tinh chỉnh khi thử dữ liệu thật**, ghi vào STATUS nếu gặp).
3. Nếu `X` tốt hơn `R` theo `cmp_quality`: `X` làm ảnh chuẩn mới; **xác minh lại từng thành viên cũ với `X`**; ai không còn khớp thì tách ra và đi lại từ bước 1 như ảnh mới. (Phải lặp tới khi ổn định; có giới hạn số vòng để chống lặp vô hạn.)
4. Nếu `X` không vào nhóm nào: so với các ảnh lẻ; nếu `verify(tốt hơn, kém hơn)` thì lập nhóm mới với ảnh tốt hơn làm chuẩn.
5. Phát `GroupAdded` / `GroupChanged` / `GroupRemoved` tương ứng.

**Kết quả cuối phải độc lập thứ tự đến**. Để bảo đảm, có một hàm `group_batch(files)` (sắp theo chất lượng giảm dần, thuật toán trong SPEC 4.6) đóng vai **bản chuẩn đối chiếu**; test so sánh kết quả gia tăng với `group_batch` trên các bộ mẫu và trên dữ liệu ngẫu nhiên. Nếu có chênh lệch không tránh được, thêm bước "settle" cuối lần quét chạy `group_batch` rồi phát các thay đổi; quyết định khi làm M1e, ghi vào DECISIONS.

`rank::cmp_quality(a, b)`: độ phân giải (w·h) giảm dần, dung lượng giảm dần, có EXIF trước, ngày sửa, đường dẫn. Là **thứ tự toàn phần ổn định** (không bao giờ trả "bằng nhau" cho hai file khác nhau, nhờ đường dẫn).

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
