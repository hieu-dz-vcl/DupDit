# DUPDIT — PROJECT AUDIT

> **CẢNH BÁO VỀ THỜI ĐIỂM:** Đây là bản chụp kiểm toán cũ ngày **2026-12-24**, tại main commit `1fc097a3c3017c1f70bfdb724b21335b23a39ee6`. Các kết luận về kiến trúc, trạng thái GUI, CLI, file actions, branch/PR và CI bên dưới chỉ đúng tại thời điểm đó; **không dùng tài liệu này để mô tả trạng thái hiện tại của main**. Đối chiếu trạng thái hiện tại tại `docs/STATUS.md` và `PROJECT_STATE.md`.
>
> **Các thay đổi đã được xử lý sau snapshot qua PR #62–#71:**
> - **#62:** gia cố SSIM, cổng aspect-ratio và scan worker.
> - **#63:** viết lại README, làm rõ phạm vi và giới hạn sản phẩm.
> - **#64:** chuyển CLI `scan` sang pipeline pHash + SSIM.
> - **#65:** ghi nhận benchmark decode/hash ảnh 139 MP từ CI.
> - **#66:** thêm hủy quét hợp tác và tiến độ worker.
> - **#67:** thêm file operations có xác minh snapshot (Copy/Move/Trash/Delete).
> - **#68:** nối Copy/Move/Delete/Trash vào GUI với hộp xác nhận.
> - **#69:** tích hợp cache SQLite normalized-luma, progress và cancellation vào desktop scan.
> - **#70:** thêm workflow gán nhãn ảnh thật riêng tư và đo pairwise bằng PowerShell.
> - **#71:** đồng bộ README/STATUS/PROJECT_STATE/ROADMAP, rút gọn checklist Windows và hiển thị số file/tổng dung lượng trong hộp xác nhận.
>
> Lưu ý: PR #67/#68 có API/luồng Trash nhưng **Windows implementation trên main tại 2026-12-31 vẫn trả Unsupported**; không suy ra rằng Recycle Bin đã hoạt động chỉ từ việc nút/luồng GUI tồn tại. Ba file handoff `00_QUY_TAC.md`, `01_CONG_VIEC.md`, `02_BAN_GIAO.md` đã bị xóa khỏi main trong các commit ngày 2026-12-31.
>
> ---
>
- Ngày kiểm toán: 2026-12-24
- Repository: `hieu-dz-vcl/DupDit`
- Default branch: `main`
- Main HEAD tại thời điểm kiểm toán: `1fc097a3c3017c1f70bfdb724b21335b23a39ee6`
- Trạng thái thao tác: chỉ đọc source/PR/branch/CI; không sửa implementation, không tạo branch, không merge/đóng PR. File báo cáo này là artifact duy nhất được tạo theo yêu cầu.

## 1. Kết luận điều hành

**DupDit đã có phần lớn thuật toán lõi, nhưng chưa phải sản phẩm hoạt động end-to-end.** Core có traversal, exact hash, decode, dHash, BK-tree candidate retrieval, ba cổng xác minh, pixel equality, GroupStore, SQLite cache và Scanner API. CLI có thể chạy scan near-duplicate và xuất CSV. Tuy nhiên, ứng dụng Windows hiện vẫn dùng một worker riêng chỉ tìm file giống hệt từng byte, không dùng Scanner trong core. Các nút thao tác file bị disable và Windows platform chưa triển khai thao tác file.

Nguyên nhân nghẽn lớn nhất không phải thiếu thuật toán mới: **các tầng đã được viết riêng nhưng chưa được nối thành một luồng sản phẩm thống nhất; đồng thời các thay đổi đang nằm trong nhiều branch/PR chồng lấn.** Vì vậy agent có thể tiếp tục làm một module riêng, tạo thêm code/test, nhưng người dùng vẫn không nhận được hành vi tương ứng trong ứng dụng.

### Snapshot GitHub

| Hạng mục | Kết quả |
|---|---|
| Branch mặc định | `main`, HEAD `1fc097a3` |
| Branch được liệt kê | 50 |
| Pull request tổng cộng | 40 |
| PR đang mở | 9: #22, #30, #32, #35, #36, #37, #38, #39, #40 |
| PR đã merge | 28: #2–#21, #24–#27, #29, #31, #33–#34 |
| PR đóng không merge | #1, #23, #28 |
| Branch protection | Tắt; API trả `protected=false` cho main |
| CI mới nhất trên main | Run #657 / `51554715848`, kết luận success |
| CI Windows mới nhất | Job Windows build/test/artifact success |
| Kiểm thử cục bộ trong phiên audit | Không chạy; bằng chứng test lấy từ GitHub Actions |

Main CI xanh không đồng nghĩa sản phẩm đạt đặc tả: CI hiện xác nhận format, clippy, test workspace và build Windows; nó không nghiệm thu UI end-to-end, thao tác file, Telex/IME hoặc dữ liệu ổ cứng thật.

### Bằng chứng benchmark mới nhất

Trong log Linux của main CI run `51554715848`, test `M1C_BENCH` in:

- Fixture PNG tổng hợp: 11.800 × 11.800 = 139.240.000 pixel.
- Tạo fixture: 4.044 ms.
- Decode: 2.624 ms.
- Hash: 19 ms.
- Peak RSS: 9.700 KiB.
- MemoryBudget: 268.435.456 byte (256 MiB).

Đây là số đo CI thực tế, nhưng `docs/BENCH.md` vẫn ghi “chưa có số đo được xác nhận trong log CI”. Cần cập nhật tài liệu ở một task riêng. Số đo này không thay thế benchmark 172 MP, JPEG progressive/CMYK/YCCK, PNG Adam7, TIFF strip lớn hoặc benchmark dữ liệu thật 40k/200k ảnh.

## 2. Đối chiếu tài liệu với source hiện tại

| Tài liệu | Tình trạng | Sai lệch / lưu ý |
|---|---|---|
| `DupScanner_SPEC.html` (đặc tả gốc được cung cấp) | Cơ sở hành vi sản phẩm | Xác định luồng scan, grouping, UI, an toàn, xử lý file và nghiệm thu. |
| `docs/SPEC.md` | Bản đặc tả hiện hành trong repo | Có quyết định mới về giới hạn file 200 MiB; cần đọc cùng ADR-018. |
| `docs/DECISIONS.md` | Có ADR-018 về giới hạn 200 MiB | Main chưa triển khai giới hạn này trong `ScanConfig`/`walk`. |
| `PROJECT_STATE.md` | Handoff mới nhất, 2026-12-24 | Ghi nhận 50 branch và 9 PR mở; trạng thái CI #38/#40/#39 đã cũ so với kết quả live. Không liệt kê branch `fix/review-2026-12-24` dù đây là nhánh chứa các safety fix quan trọng và có CI xanh. |
| `docs/STATUS.md` | Cũ, cập nhật 2026-12-23 sau PR #11 | Không phản ánh GroupStore, Scanner, CLI scan, PR/branch hiện tại; nhiều kết luận đã lỗi thời. |
| `docs/ROADMAP.md` | Có checkbox đã đánh dấu xong | Mục giới hạn 200 MiB được đánh dấu xong nhưng code main chưa có `max_file_bytes`; Scanner M1f được đánh dấu đã có nhưng app chưa dùng Scanner. |
| `docs/ARCHITECTURE.md` | Thiết kế mục tiêu, không phải trạng thái thực thi | Mô tả parallel walk, pool I/O/CPU, emit exact sớm, module `actions`, `release.yml`; các phần này chưa có đầy đủ trong main. |
| `README.md` | Rất lỗi thời | Vẫn nói chưa có giải mã ảnh và giao diện hoàn chỉnh, đồng thời trạng thái chỉ đến M1b. |
| `docs/BENCH.md` | Lỗi thời so với CI | Đã có log M1C_BENCH thực tế nhưng tài liệu vẫn ghi đang chờ log. |
| `CLAUDE.md` | Có quyết định 200 MiB và quy tắc an toàn | Phù hợp với SPEC/ADR-018; tuy nhiên hướng dẫn commit trực tiếp main xung đột với ADR-014 về phát triển trên branch riêng. |
| `docs/WINDOWS-UI-CHECKLIST.md` | Có checklist, chưa nghiệm thu | Các mục đều chưa đánh dấu; chưa có bằng chứng Telex/IME và trải nghiệm UI thực tế trên Windows. |

**Lưu ý về giới hạn ảnh:** HTML gốc không đặt giới hạn megapixel; bản SPEC/ADR mới trong repo đặt giới hạn dung lượng file 200 MiB, không đặt giới hạn megapixel. Đây là quyết định mới hơn và phải được thực thi. Main hiện chưa tuân thủ.

## 3. Trạng thái từng module

Quy ước: “Có code” không đồng nghĩa “đã test”; “test có trong repo” không đồng nghĩa “đã chạy”; “CI xanh” không đồng nghĩa “đã nghiệm thu trên Windows/dữ liệu thật”.

| Module | Code hiện tại | Test/CI | Đánh giá so với đặc tả |
|---|---|---|---|
| File traversal | `core/src/walk.rs`: walkdir, lọc extension/min bytes/excluded dirs, bỏ symlink/reparse point, loại root lồng nhau, interleave nhiều root, hỗ trợ cancellation. | Có test trong core; main CI xanh. | **Một phần.** Chưa có giới hạn 200 MiB trên main. Walk hiện thu thập danh sách trước, không phải pipeline streaming/parallel như kiến trúc. `Platform::normalize_path` mặc định trả nguyên path; Windows chưa chuyển sang extended-length path cho đường dẫn >260 ký tự. |
| Image decoding | JPEG reduced-IDCT; PNG streaming theo dòng, Adam7 fallback; TIFF strip/tile; WebP/BMP qua image crate; EXIF orientation, alpha, TIFF 16-bit và MemoryBudget. | Có regression tests; CI benchmark PNG 139.24 MP. | **Một phần khá sâu.** AVIF trả unsupported; TIFF planar-separated và JPEG grayscale 16-bit/lossless chưa hỗ trợ. Main chưa có guard 200 MiB, chưa catch panic decoder; progressive JPEG reservation chưa tính đủ hệ số DCT theo kích thước nguồn. Chưa nghiệm thu các định dạng/fixture khó trên dữ liệu thật. |
| Hashing | BLAKE3 full-file hash cho exact; dHash64 và dHash256 từ gray256. | Có unit/regression tests; CI xanh trên main. | **Đã triển khai lõi.** Chưa có bằng chứng benchmark 40k/200k ảnh thực. |
| Exact duplicate detection | `core/src/exact.rs`: bucket theo size rồi hash file; CLI exact hoạt động. | Có test; CI xanh. | **Đã triển khai**, nhưng app chỉ dùng exact path này và không đưa exact groups lên UI trong lúc quét. |
| Near-duplicate candidate retrieval | BK-tree trên dHash64, query Hamming threshold; test đối chiếu candidate với cách vét cạn. | Có test matcher; CI main xanh. | **Đã có implementation recall-safe theo dHash64.** PR #36 đề xuất multi-hash/pHash nhưng chưa có labelled corpus chứng minh cần thiết; không nên đưa vào main lúc này. |
| Final verification | `matcher.rs`: aspect ratio, dHash256, block difference; `pixel.rs`: full pixel compare cho cặp đã gắn cờ. | Có test riêng các gate; CI main xanh. | **Đã có logic cốt lõi.** Chưa nghiệm thu toàn bộ bảng SPEC trên fixture end-to-end; main chưa catch panic trong full pixel compare. |
| Grouping / GroupStore | Reference-based grouping, không ghép bắc cầu; đổi reference có thể split group; mutable candidate index tránh rebuild cho mutation không liên quan. | Có randomized differential tests so incremental với batch; CI main xanh. | **Đã có logic và test tốt.** Main vẫn gọi `upsert` từng ảnh; `group_contains` duyệt tuyến tính toàn bộ group/member. PR #38/#40 batching và PR #32 membership index chưa vào main. |
| SQLite cache | `core/src/cache/mod.rs`: WAL, schema/hash version, path+size+mtime key, gray256/hash, batch 50, skipped table, action_log table. | Có unit tests về cache/schema/batch/resume; CI main xanh. | **Có module nhưng chưa thành tính năng người dùng.** `cache_path` mặc định None; app không cấu hình cache; CLI scan main không có `--cache`. Scanner bỏ qua lỗi open/get/store bằng `.ok()`/bỏ qua Result; không báo lỗi cache. `record_skipped` và action_log chưa được tích hợp vào luồng sản phẩm. |
| Background scanning | `core/src/scan.rs`: Scanner/ScanHandle, bounded sync channel, pause/resume/stop, Progress và group events. | Có scanner tests; CI main xanh. | **Có API nhưng chưa được app sử dụng.** Walk hoàn tất trước, exact pass hoàn tất trước, decode tuần tự từng file. Chưa tách I/O/CPU pool; không dùng rayon. Mỗi ảnh gọi GroupStore riêng và clone snapshot group trước khi emit diff. |
| CLI | Có `exact`, `bench`, `scan`, CSV export. `scan` thực hiện decode/hash/group theo batch riêng. | Có test/export; CI main xanh. | **Có thể dùng để kiểm thử core near-duplicate**, nhưng pipeline scan trùng lặp với Scanner, chạy đồng bộ và chỉ xuất kết quả cuối; chưa có `--min-bytes`, `--max-dist`, `--cache` trên main. Branch `feat/m1f-scan-cli-options` có phần parser/cache option nhưng chưa tích hợp. |
| UI / preview | Egui native, folder picker, drag-drop, danh sách dọc ảo hóa, mỗi group cuộn ngang, thumbnail 64×64 giới hạn. | CI Windows build thành công; chưa có nghiệm thu GUI thực tế. | **Prototype dùng được cho exact-only.** `app/src/scan_worker.rs` tự chạy walk+exact, không gọi `core::Scanner`; gửi toàn bộ Groups một lần sau khi quét xong. Thiếu near duplicate, live group events, progress thật, pause/resume/stop, sorting/filter, zoom Ctrl+wheel/Alt+wheel, thông tin metadata đầy đủ. |
| File operations | Trait Platform có `trash`, `reveal`, `open`. | Chưa có test hành động file end-to-end. | **Chưa triển khai.** `platform/windows.rs` trả Unsupported/TODO cho cả ba; không có `core::actions` module; ba nút Delete/Move/Copy trong app bị disable. |
| Logging / recovery | Cache có bảng skipped và action_log; có API ghi skipped snapshot; Scanner phát ScanEvent::Skipped. | Có cache tests. | **Chưa nối hoàn chỉnh.** Main Scanner không gọi `record_skipped`/write skipped.txt; cache errors bị bỏ qua; action_log chưa có API ghi/hoàn tác. PR #22 có helper skipped log nhưng branch cũ và không merge được. |
| Benchmark / testing | testkit sinh fixture, folder fingerprint; unit/integration tests; benchmark PNG 139 MP trong CI. | Main CI xanh; benchmark CI có log. | **Một phần.** Chưa có một bài nghiệm thu end-to-end chạy toàn bộ bảng SPEC qua Scanner. Chưa có số đo labelled corpus/40k/200k; chưa benchmark đủ JPEG progressive/CMYK/YCCK, Adam7, TIFF strip lớn, 172 MP. |
| Windows build / release | CI Windows test workspace, release build app và upload artifact. | Main CI run #657 Windows job success. | **Build artifact có, release chưa có.** Chưa có workflow tag release/checksum; WindowsPlatform chưa có trash/reveal/open, SSD detection, long-path normalization. Chưa có xác nhận UI/IME từ người dùng. |

## 4. Nguyên nhân nghẽn — xếp theo ảnh hưởng

### BLOCKER-1 — App không dùng pipeline core

- Vị trí: `crates/app/src/main.rs` khai báo `mod scan_worker`; `crates/app/src/scan_worker.rs` gọi `walk_roots` + `find_exact_groups`, rồi mới tạo preview cho exact members.
- Đối chiếu: `crates/core/src/scan.rs` đã có Scanner, ScanHandle, ScanEvent và near-match grouping, nhưng app không gọi API này.
- Bằng chứng hành vi: UI nhận `ScanMessage::Groups` một lần sau khi worker hoàn tất; status hiển thị “trùng byte”; ba action buttons bị disable.
- Hậu quả: phần lớn tiến bộ core không xuất hiện trong sản phẩm. App không tìm near-duplicate, không hiện nhóm dần, không dùng cache/Scanner controls.
- Công việc bị chặn: nghiệm thu UI, hiệu năng scan, thao tác trên nhóm near-duplicate, release.
- Hướng xử lý: thay worker exact-only bằng adapter tiêu thụ ScanHandle/ScanEvent; giữ UI thread chỉ đọc event và cập nhật view-model.

### BLOCKER-2 — Chưa có thao tác file an toàn

- Vị trí: `crates/core/src/platform/windows.rs` — `trash`, `reveal`, `open` vẫn TODO/Unsupported; `crates/core/src/lib.rs` không có actions module; `crates/app/src/main.rs` disable Delete/Move/Copy.
- Bằng chứng: WindowsPlatform hiện chỉ triển khai nhận diện reparse point; is_ssd trả None; normalize_path giữ nguyên path.
- Hậu quả: người dùng không thể thực hiện mục tiêu chính là chọn ảnh thừa rồi Delete/Move/Copy.
- Công việc bị chặn: M4, nghiệm thu thao tác file, bản phát hành có ích.
- Hướng xử lý: triển khai action service có preflight kiểm tra file tồn tại/size/mtime, không ghi đè, conflict rename, trash mặc định, nhật ký và cập nhật GroupStore; chỉ test trên temp directory.

### BLOCKER-3 — Main vi phạm giới hạn 200 MiB và thiếu containment cho decoder

- Vị trí: `docs/SPEC.md` §4.2 và ADR-018 chốt giới hạn 200 MiB; nhưng `crates/core/src/config.rs` main không có `max_file_bytes`, `walk.rs` chỉ lọc min_bytes, `decode/mod.rs` main không catch panic.
- Bằng chứng đối chiếu: branch `fix/review-2026-12-24` đã thêm `DEFAULT_MAX_FILE_BYTES`, kiểm tra ở walk, validate config, catch panic decoder/pixel compare và tính thêm progressive JPEG coefficient memory. Branch head `0e943756` có CI run `51483186576` success.
- Hậu quả: main vẫn có thể mở file vượt giới hạn; file hỏng có thể panic làm chết worker; progressive JPEG có thể dùng bộ nhớ lớn hơn reservation hiện tại.
- Công việc bị chặn: an toàn và ổn định scan trên thư viện ảnh thực.
- Hướng xử lý: dùng `fix/review-2026-12-24` làm nguồn canonical để rebase/port safety fixes; lấy phần ghi `skipped.txt` cần thiết từ PR #22, không merge PR #22 nguyên trạng.

### BLOCKER-4 — Scanner chưa đáp ứng mô hình hiệu năng và cập nhật trực tiếp

- Vị trí: `crates/core/src/scan.rs` gọi walk toàn bộ, exact pass, sau đó decode tuần tự; mỗi file gọi `store.upsert` và tạo snapshot group trước/sau để emit diff. `Cargo.toml` không có rayon/crossbeam; code dùng std mpsc.
- Đối chiếu: `docs/ARCHITECTURE.md` mô tả pool I/O/CPU tách riêng, parallel walk, cache writer, matcher/group owner và emit exact sớm.
- Hậu quả: với tập ảnh nhiều near-candidate, GroupStore có thể rebuild nhiều lần; clone/diff group snapshot theo từng ảnh làm tăng chi phí. Quá trình không có I/O/CPU concurrency theo thiết kế.
- Công việc bị chặn: scan 40k ảnh, HDD/SSD scheduling, live UI smoothness.
- Hướng xử lý: tích hợp batch ingestion PR #38/#40 trước; đo baseline và profile theo stage trước khi thay đổi thuật toán hoặc thêm parallelism.

### BLOCKER-5 — Cache/skipped/recovery có code nhưng chưa vận hành đáng tin cậy

- Vị trí: `core/src/scan.rs` mở cache bằng `Cache::open(path).ok()`, lookup dùng `.ok()`, ghi batch bỏ qua Result; `ScanConfig::cache_path` mặc định None. `Cache::record_skipped` không được gọi trong Scanner.
- Hậu quả: lỗi cache có thể bị che giấu, app không có cache mặc định, skipped không được ghi vào skipped.txt bởi luồng chính; người dùng không biết scan đang mất cache hay chỉ chạy chậm.
- Công việc bị chặn: resume thực tế từ app/CLI, nghiệm thu crash/restart, chẩn đoán file lỗi.
- Hướng xử lý: đưa cache config ra CLI/UI, lỗi cache phải được báo có kiểm soát; tích hợp skipped log thống nhất vào luồng Scanner, test kill/restart.

### BLOCKER-6 — Branch/PR phân mảnh và kiểm thử không đồng nhất

- Bằng chứng: 50 branch, 9 PR mở; #40 phụ thuộc #38; #35 dựa trên branch riêng `fix/windows-test-platform-stub`; #35/#37 cùng thay đổi UI; #22 có implementation cũ trong khi `fix/review-2026-12-24` đã có safety fix mới hơn.
- CI live: #38/#39/#40 success; #32 failure test; #36 failure clippy; #35/#37 failure formatting/compile; #22/#30 action_required (không có bằng chứng test).
- Main không bật branch protection dù ADR-014 yêu cầu làm trên branch riêng và chỉ merge khi review/CI xanh.
- Hậu quả: agent có thể sửa cùng module ở nhiều branch, làm test cũ, tạo PR stacked không rõ thứ tự; trạng thái “đã làm” trong tài liệu không phản ánh main.
- Hướng xử lý: chọn một branch canonical cho mỗi concern, rebase theo thứ tự, đóng PR trùng/lỗi thời sau khi chuyển phần cần giữ; không bulk-delete branch trước khi đối chiếu unique commits.

### Các khoảng trống quan trọng nhưng không phải nút thắt đầu tiên

- Không có release workflow theo tag/checksum; chỉ có CI build/upload artifact.
- Không có benchmark labelled corpus; PR #39 mới có protocol và template rỗng.
- Chưa có nghiệm thu Telex/IME, đường dẫn dài, ổ ngoài, file bị khóa và thao tác file trên Windows.
- README, STATUS và BENCH không còn là mô tả trạng thái đáng tin cậy; PROJECT_STATE nên là handoff nhưng cũng cần cập nhật sau khi có kết quả audit.

## 5. PR đang mở — diff, CI và quyết định đề xuất

| PR | Nội dung/diff thực tế | CI live | Quan hệ / quyết định |
|---|---|---|---|
| #40 | 2 commits, 1 file `core/src/scan.rs`, thêm test GroupStore batch event khi reference cải thiện. | Success | **CONTINUE → MERGE sau #38.** Base trực tiếp là branch `perf/scan-group-ingestion-batches`; không merge trước base. |
| #39 | 3 commits, 3 file docs/template benchmark labelled near-duplicate. | Success | **MERGE sau rebase.** Chỉ là protocol + template; chưa có corpus hoặc score, không được tuyên bố đã nghiệm thu search quality. |
| #38 | 3 commits, 3 files; batch GroupStore ingestion trong Scanner, docs kiến trúc/prototype reference. | Success | **REBASE → CONTINUE/MERGE trước #40.** Cần benchmark trước/sau trên workload nhiều candidate để chứng minh batch giải quyết rebuild overhead. |
| #37 | 1 commit, chỉ sửa theme/layout trong `app/src/main.rs`. | Failure: rustfmt và Windows compile báo không có `Context::style`/`set_style`. | **CLOSE.** Chỉ là theme; cùng diff với #35; không phải ưu tiên sản phẩm. |
| #36 | 39 commits, 13 files, thêm pHash/multi-hash candidate retrieval và benchmark code. | Failure: Clippy `needless_range_loop` tại `core/src/hash.rs:133`. | **CLOSE PR, giữ branch làm research archive.** Chưa có labelled corpus; không thay candidate retrieval đang có trước khi chứng minh recall/false-positive bằng dữ liệu. |
| #35 | 1 commit theme/layout giống #37; base là `fix/windows-test-platform-stub`, không phải main. | Failure: rustfmt và Windows compile API theme. | **CLOSE.** Trùng #37 và kéo theo base branch chưa tích hợp. |
| #32 | 2 commits, 1 file GroupStore; thêm HashSet membership index. | Failure Linux + Windows: test `membership_index_tracks_rebuilds_and_unrelated_mutations` assert FileId(2) không còn trong group sau replacement, nhưng thực tế file 2 vẫn khớp file 3; assertion kỳ vọng sai. Mergeable=false. | **REBASE → CONTINUE.** Sửa test để đối chiếu membership index với groups thật; chạy lại CI. |
| #30 | 1 commit, 5 files; thêm explicit GroupStore invariants (reference quality, unique membership, direct verify), ADR-019 và cập nhật roadmap/status. | Action required; chưa có job/test result. Mergeable=false. | **REBASE → CONTINUE sau #32.** Phần invariant test có giá trị bổ sung; không lấy tài liệu trạng thái cũ làm sự thật. |
| #22 | 14 commits, 10 files; giới hạn 200 MiB, skipped log và thay đổi CLI/app. | Action required; chưa có job/test result. Mergeable=false; branch 17 commits behind main. | **CLOSE sau khi chuyển phần cần giữ.** Implementation cũ hơn branch `fix/review-2026-12-24`; chuyển skipped-log/direct guard nếu cần, không merge nguyên PR. |

### PR đã đóng

- Đã merge: #2–#21, #24–#27, #29, #31, #33–#34. Không mở lại các PR này.
- Đóng không merge: #1, #23, #28. Giữ trạng thái closed; chỉ lấy lại commit nếu chứng minh còn code chưa có trên main.

## 6. Branch inventory — toàn bộ 50 branch

Ahead/behind là kết quả compare branch với main tại thời điểm kiểm toán. Các branch được khuyến nghị CLOSE/ARCHIVE không đồng nghĩa xóa ngay; chỉ dọn sau khi xác nhận không còn unique commit cần giữ. Không bulk-delete.

| # | Branch | Ahead / behind | Quyết định đề xuất | Lý do |
|---:|---|---:|---|---|
| 1 | `bench/m1c-172mp` | 1 / 24 | CONTINUE (benchmark only) | Giữ như ứng viên benchmark 172 MP; không nhập code trước khi safety cap được thống nhất và fixture hợp lệ. |
| 2 | `feat/app-live-exact-scan` | 10 / 26 | CLOSE | Luồng exact-only đã có trên main; app worker hiện tại vẫn exact-only. |
| 3 | `feat/app-thumbnail-previews` | 12 / 26 | CLOSE | Preview 64×64 đã có trên main. |
| 4 | `feat/app-thumbnail-previews-v2` | 5 / 24 | CLOSE | Biến thể preview cũ; main đã có preview worker. |
| 5 | `feat/core-config-filter-normalization` | 2 / 26 | CLOSE | Config/validation normalization đã được tích hợp ở main. |
| 6 | `feat/core-scan-config-validation` | 3 / 30 | CLOSE | Validation hiện có trong core và CI. |
| 7 | `feat/live-reclaimable-progress` | 3 / 4 | CLOSE | Progress/reclaimable bytes đã có trong Scanner/main. |
| 8 | `feat/m1e-group-store` | 9 / 20 | CLOSE | GroupStore đã có trên main. |
| 9 | `feat/m1e-grouping-property-tests` | 1 / 26 | CLOSE | Main đã có randomized differential tests. |
| 10 | `feat/m1e-matcher-groups` | 0 / 36 | CLOSE | Hoàn toàn behind main. |
| 11 | `feat/m1e-verify-gates` | 1 / 31 | CLOSE | Verify gates đã có trong main/tests. |
| 12 | `feat/m1f-benchmark-stages` | 15 / 31 | CLOSE | Blob `crates/cli/src/bench.rs` trùng main; không cần giữ branch cũ. |
| 13 | `feat/m1f-scan-cli-csv` | 8 / 26 | CLOSE | `crates/cli/src/scan.rs` trùng main. |
| 14 | `feat/m1f-scan-cli-options` | 1 / 5 | CONTINUE (extract later) | Có parser `--min-bytes`, `--max-dist`, `--cache`; rebase/port sau khi CLI dùng Scanner thống nhất, không merge nguyên pipeline cũ. |
| 15 | `feat/m1f-scan-pipeline` | 7 / 31 | CLOSE | Export/scan pipeline đã có phiên bản mới hơn trên main. |
| 16 | `feat/m1f-scanner-cli-bench` | 3 / 61 | CLOSE | Chỉ còn placeholder .gitkeep. |
| 17 | `feat/m1f-scanner-cli-bench-v2` | 0 / 32 | CLOSE | Behind main, không có commit riêng. |
| 18 | `feat/m3-live-scan-ui` | 2 / 61 | CLOSE | Chỉ placeholder .gitkeep. |
| 19 | `feat/m4-file-actions` | 1 / 61 | CLOSE | Chỉ placeholder .gitkeep; chưa có implementation. |
| 20 | `feat/m5-zoom-scroll` | 1 / 61 | CLOSE | Chỉ placeholder .gitkeep. |
| 21 | `feat/m6-release-pipeline` | 1 / 61 | CLOSE | Chỉ placeholder .gitkeep. |
| 22 | `feat/sqlite-cache` | 0 / 62 | CLOSE | Cache đã được tích hợp trên main. |
| 23 | `feat/windows-segoe-font` | 0 / 40 | CLOSE | Font setup đã có trên main. |
| 24 | `fix/cancellable-directory-walk` | 14 / 5 | CLOSE | Cancellation/walk control đã có trên main; branch là phiên bản lịch sử cũ hơn. |
| 25 | `fix/image-size-limit-200mib` | 14 / 17 | CLOSE sau port | Là head PR #22, stale và không mergeable; dùng branch fix/review làm nguồn canonical. |
| 26 | `fix/review-2026-12-24` | 5 / 6 | REBASE / CONTINUE | Canonical safety patch: 200 MiB, decoder panic containment, progressive JPEG memory, UI worker disconnect, Cargo.lock; CI run #51483186576 success. |
| 27 | `fix/windows-test-platform-stub` | 15 / 5 | CLOSE / ARCHIVE | Có thay đổi test stub cho Windows, nhưng main Windows CI đã xanh; tách riêng chỉ khi test Windows cần stub. Không dùng làm base cho PR theme #35. |
| 28 | `main` | 0 / 0 | KEEP | Default branch. Main chưa bật branch protection. |
| 29 | `perf/group-store-avoid-deep-clone` | 1 / 18 | CLOSE | Move-based rebuild đã có trong GroupStore main. |
| 30 | `perf/groupstore-member-lookup` | 2 / 6 | REBASE / CONTINUE | PR #32; fix assertion sai và CI trước khi cân nhắc merge. |
| 31 | `perf/groupstore-skip-unaffected-rebuilds` | 8 / 9 | CLOSE | MutableCandidateIndex/skip unaffected rebuild đã có trong main. |
| 32 | `perf/scan-group-ingestion-batches` | 3 / 1 | REBASE / CONTINUE | PR #38; batch ingestion là thay đổi có ích, CI xanh; cần benchmark và merge trước #40. |
| 33 | `preview/windows-portable-candidate` | 1 / 1 | CLOSE | PR #37; trùng theme #35 và CI compile/format fail. |
| 34 | `research/labelled-search-benchmark` | 3 / 1 | CONTINUE / MERGE | PR #39; giữ protocol và template, nhưng chưa có corpus/score. |
| 35 | `research/search-quality-multihash` | 39 / 5 | CLOSE PR / ARCHIVE branch | PR #36 chưa qua Clippy và chưa có labelled evaluation; không đưa vào production. |
| 36 | `test/core-config-validation-boundaries` | 0 / 15 | CLOSE | Behind main; validation tests đã có trên main. |
| 37 | `test/decode-benchmark` | 0 / 47 | CLOSE | Behind main; benchmark 139 MP hiện chạy từ main CI. |
| 38 | `test/groupstore-batch-event-diff` | 5 / 1 | CONTINUE | PR #40; stacked trên #38, CI xanh; merge sau base. |
| 39 | `test/m1e-group-properties` | 1 / 24 | CLOSE | Main đã có GroupStore property/differential tests. |
| 40 | `test/m1e-grouping-properties` | 3 / 31 | CLOSE | Cũ và trùng coverage main. |
| 41 | `test/m1e-groupstore-batch-randomized` | 1 / 7 | CLOSE | Batch randomized tests đã được tích hợp qua PR #31/main. |
| 42 | `test/m1e-groupstore-differential-stress` | 1 / 14 | CLOSE | PR cũ #28 đóng; main đã có randomized differential tests. |
| 43 | `test/m1e-groupstore-randomized-invariants` | 0 / 10 | CLOSE | PR #26 đã merge; main có randomized invariant/differential coverage. |
| 44 | `test/m1e-verify-gates` | 2 / 31 | CLOSE | Verify gate tests đã có trong main. |
| 45 | `test/m1e-verify-gates-coverage` | 1 / 20 | CLOSE | Branch cũ; main có test verify gate focused. |
| 46 | `test/m1e-verify-gates-focused` | 1 / 19 | CLOSE | File/test tương ứng đã có trong main. |
| 47 | `test/m1f-scan-readonly` | 1 / 25 | CLOSE | CLI scan hiện có trên main; test cũ không còn là nguồn chuẩn. |
| 48 | `test/m7-real-data-acceptance` | 2 / 61 | CLOSE / ARCHIVE | Chỉ placeholder; chưa có real-data corpus. |
| 49 | `ui/beige-readable-results` | 16 / 5 | CLOSE | PR #35; theme trùng #37, base branch chưa tích hợp, CI fail. |
| 50 | `work/m1e-property-invariants` | 1 / 8 | REBASE / CONTINUE | PR #30; explicit invariant assertions còn giá trị; xử lý sau #32 vì cùng sửa group_store.rs. |

## 7. Thứ tự triển khai theo phụ thuộc

### Sơ đồ

```text
T0 Safety patch (200 MiB + decoder panic + skipped log)
  |
  v
T1 GroupStore batch ingestion (#38 -> #40)
  |
  v
T2 GroupStore membership index + invariant tests (#32 -> #30)
  |
  v
T3 Unify CLI with core Scanner + cache/config/error reporting
  |
  v
T4 Connect Windows UI to ScanHandle/ScanEvent
  |
  v
T5 Implement safe Windows file operations + action log
  |
  v
T6 End-to-end acceptance suite + read-only fingerprint tests
  |
  v
T7 Real-data benchmark / tune only from evidence
  |
  v
T8 Windows smoke test + release workflow/tag/checksum
```

T1 và T2 đều nằm trên GroupStore/Scanner path nhưng khác file chính; vẫn nên làm tuần tự để giảm conflict và giữ một nguồn kết quả chuẩn. Không làm pHash/multi-hash trước T7.

### Task triển khai chi tiết

#### T0 — Đưa safety fixes vào mainline (task đầu tiên)

- **Mục tiêu duy nhất:** bảo đảm giới hạn 200 MiB và lỗi decoder không làm hỏng lượt scan; main tuân thủ SPEC/ADR-018.
- **Phạm vi:** `core/src/config.rs`, `validation.rs`, `walk.rs`, `decode/mod.rs`, `decode/jpeg.rs`, `pixel.rs`, `app/src/main.rs`, `app/src/scan_worker.rs`, `core/src/types.rs`, tài liệu liên quan.
- **Nguồn thay đổi:** rebase branch `fix/review-2026-12-24` lên main; chuyển phần skipped-log/direct guard cần thiết từ PR #22. Không merge PR #22 nguyên trạng.
- **Phụ thuộc:** không.
- **Điều kiện hoàn thành:** file >200 MiB bị bỏ qua trước khi mở/giải mã; file đúng 200 MiB không bị loại chỉ vì vượt biên; decoder/pixel panic được chuyển thành skipped error; progressive JPEG reservation tính hệ số DCT nguồn; worker chết thì UI thoát trạng thái scanning; skipped path + reason được ghi theo quy định; scan tiếp tục sau file lỗi.
- **Test/bằng chứng:** boundary tests 200 MiB và 200 MiB + 1 byte; corrupt decoder test; progressive JPEG memory test; worker-disconnect UI test; skipped.txt test; `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; CI Linux + Windows xanh.

#### T1 — Hoàn tất batch ingestion và event diff của GroupStore

- **Mục tiêu duy nhất:** giảm rebuild/diff lặp khi Scanner nhận từng file bằng batch ingestion đã được test.
- **Phạm vi:** `core/src/scan.rs`, `docs/ARCHITECTURE.md`, `docs/PROTOTYPE_REFERENCE.md`.
- **Phụ thuộc:** T0; PR #38 là base, #40 là test stacked.
- **Điều kiện hoàn thành:** rebase #38 lên main, CI xanh; merge #38 trước #40; event GroupAdded/Changed/Removed đúng khi reference đổi và group bị split.
- **Test/bằng chứng:** test #40; so kết quả GroupStore sau batch với batch builder; benchmark dense candidate workload trước/sau và lưu số liệu, không chỉ kết luận “nhanh hơn” bằng cảm giác.

#### T2 — Hoàn tất membership index và invariant tests

- **Mục tiêu duy nhất:** lookup membership không quét toàn bộ groups và bảo vệ invariant GroupStore bằng test độc lập.
- **Phạm vi:** `core/src/group_store.rs`, `docs/DECISIONS.md`, roadmap/status chỉ khi dữ liệu đã được xác nhận.
- **Phụ thuộc:** T1 để tránh nhiều nhánh sửa đồng thời; xử lý #32 trước #30.
- **Điều kiện hoàn thành:** #32 được rebase; sửa test expectation để FileId(2) được giữ trong membership nếu nó vẫn thuộc group với FileId(3); membership index luôn bằng tập member IDs thực tế sau upsert/replace/remove/remove_many; sau đó rebase #30 và chỉ giữ invariant tests còn thiếu.
- **Test/bằng chứng:** randomized mutation sequences; direct verify với reference; unique membership; reference có chất lượng cao nhất; incremental result == batch result; CI Linux/Windows xanh.

#### T3 — Hợp nhất CLI vào Scanner và làm cache có thể vận hành

- **Mục tiêu duy nhất:** chỉ có một pipeline scan chuẩn cho CLI và app, không duy trì hai implementation decode/hash/group độc lập.
- **Phạm vi:** `core/src/scan.rs`, `core/src/cache/mod.rs`, `cli/src/scan.rs`, `cli/src/main.rs`, `core/src/config.rs`.
- **Phụ thuộc:** T0–T2.
- **Điều kiện hoàn thành:** CLI dùng ScanHandle/ScanEvent; hỗ trợ `--csv`, `--min-bytes`, `--max-dist`, `--cache`; cache open/read/write errors không bị nuốt; cache path có lựa chọn rõ; skipped file được ghi nhất quán; CSV schema đúng SPEC.
- **Test/bằng chứng:** scan lần 1 và lần 2 có đếm cache hit/decode; sửa một file chỉ xử lý lại file đó; kill/restart cho kết quả giống chạy một mạch; cache corrupt/open failure báo rõ; CSV path có dấu/phẩy/quote/newline được escape.

#### T4 — Nối Windows UI vào Scanner event stream

- **Mục tiêu duy nhất:** app hiển thị kết quả near-duplicate từ core Scanner trong khi scan còn chạy.
- **Phạm vi:** `app/src/main.rs`, `app/src/scan_worker.rs` hoặc adapter tương ứng; model/view-model và preview path.
- **Phụ thuộc:** T3.
- **Điều kiện hoàn thành:** UI dùng ScanHandle; nhận Progress, GroupAdded, GroupChanged, GroupRemoved, Skipped, Finished; không đợi toàn bộ scan mới hiện groups; pause/resume/stop; scroll không nhảy khi group mới đến; preview có memory cap; UI không block.
- **Test/bằng chứng:** unit tests adapter/event ordering; stress test hàng nghìn group; CI Windows build; người dùng thử folder picker, tên file tiếng Việt, Telex/IME, scroll trên Windows.

#### T5 — Triển khai thao tác file an toàn

- **Mục tiêu duy nhất:** bật Delete/Move/Copy/Open in folder/Open in app theo SPEC.
- **Phạm vi:** thêm `core/src/actions.rs`, cập nhật `core/src/lib.rs`, `platform/windows.rs`, `cache/mod.rs`, `app/src/main.rs`.
- **Phụ thuộc:** T0 và T4.
- **Điều kiện hoàn thành:** chỉ thao tác file đã tick; kiểm tra file còn tồn tại và size/mtime chưa đổi ngay trước hành động; không ghi đè; trùng tên đổi tên; Delete mặc định vào Recycle Bin; Move/Delete cập nhật tất cả group liên quan; Copy không loại file khỏi group; log đầy đủ.
- **Test/bằng chứng:** mọi test phá hủy chỉ trên temp directory tự tạo; test race file missing/changed; duplicate destination name; log; group updates; Windows CI và người dùng xác nhận Recycle Bin/Explorer/default app.

#### T6 — Nghiệm thu end-to-end theo SPEC

- **Mục tiêu duy nhất:** chứng minh hành vi từ chọn folder tới group/action đúng, không chỉ test từng module.
- **Phạm vi:** `crates/testkit`, `core/tests`, app adapter tests.
- **Phụ thuộc:** T3–T5.
- **Điều kiện hoàn thành:** chạy bộ fixture theo SPEC: exact, same pixels, near, shared title-block hard negatives, A/B/C non-transitive, TIFF 16-bit, EXIF orientation, corrupt file, 200 MiB boundaries, long paths; folder fingerprint không đổi sau scan.
- **Test/bằng chứng:** expected groups so với kết quả Scanner; SHA-256 + mtime + file count trước/sau; file action tests; CI Linux/Windows xanh; ghi rõ ca nào chưa hỗ trợ.

#### T7 — Benchmark dữ liệu thật và hiệu chỉnh ngưỡng

- **Mục tiêu duy nhất:** đo hiệu năng và chất lượng trên dataset có nhãn trước khi thay thuật toán hoặc tuning.
- **Phạm vi:** `crates/cli/src/bench.rs`, `docs/BENCH.md`, PR #39 templates, benchmark harness.
- **Phụ thuộc:** T6.
- **Điều kiện hoàn thành:** đo 40k/200k ảnh; tách traversal/read/decode/hash/candidate/verify/group; ghi median/p95, peak RSS, memory budget, HDD/SSD và runner; báo recall và false-positive rate riêng trên positives/hard negatives.
- **Test/bằng chứng:** labelled corpus có quyền sử dụng và tách biệt dữ liệu riêng tư; kết quả có SHA/OS/Rust/runner; chỉ cân nhắc pHash/multi-hash nếu số liệu chứng minh dHash hiện tại thiếu recall hoặc quá chậm.

#### T8 — Hoàn thiện Windows release

- **Mục tiêu duy nhất:** tạo bản portable phát hành có thể kiểm chứng.
- **Phạm vi:** `.github/workflows/release.yml`, `.github/workflows/ci.yml`, release docs/checksum.
- **Phụ thuộc:** T5–T7.
- **Điều kiện hoàn thành:** tag tạo artifact .exe và checksum; Windows 10/11 x64; cấu hình portable cạnh exe; không phụ thuộc trình duyệt; release artifact mở được.
- **Test/bằng chứng:** CI tag run, checksum verification, Windows smoke checklist, xác nhận UI/IME và file operations thực tế.

## 8. Task đầu tiên sau audit

**T0 — tích hợp safety fixes từ `fix/review-2026-12-24` vào mainline, đồng thời chuyển phần skipped-log cần thiết từ PR #22.**

Lý do chọn T0 trước:
1. Giới hạn 200 MiB đã được chốt trong SPEC/ADR nhưng main chưa thực thi.
2. Main chưa catch decoder panic và chưa tính đủ bộ nhớ progressive JPEG.
3. Đây là lỗi an toàn/ổn định có thể làm scan xử lý file vượt giới hạn hoặc chết giữa chừng.
4. Đã có branch chứa phần lớn cách sửa và CI xanh (`0e943756`, run `51483186576`), nên đây là đường ngắn nhất có bằng chứng để đưa main về đúng quyết định hiện hành.
5. Xử lý T0 trước giúp các bước tích hợp Scanner/UI phía sau không dựa trên decoder chưa có guard.

**Không bắt đầu T1 hoặc task khác trong bước audit này.** Chờ prompt tiếp theo.

## 9. Bằng chứng kiểm toán đã thu thập

- Main HEAD: `1fc097a3c3017c1f70bfdb724b21335b23a39ee6`.
- Main CI run #657: `51554715848`; Linux and Windows jobs success.
- M1C benchmark line trong Linux log: `M1C_BENCH width=11800 height=11800 pixels=139240000 generation_ms=4044 decode_ms=2624 hash_ms=19 peak_rss_kib=Some(9700) budget_limit_bytes=268435456`.
- `fix/review-2026-12-24` head: `0e943756041e51611a9391918d1db8031d9b78f9`; CI run `51483186576` success.
- PR CI:
  - #40 run `51554674415`: success.
  - #39 run `51542973461`: success.
  - #38 run `51513577583`: success.
  - #37 run `51510396839`: failure (rustfmt + Windows compile API error).
  - #36 run `51506921587`: failure (Clippy at `hash.rs:133`).
  - #35 run `51503537009`: failure (rustfmt + Windows compile API error).
  - #32 run `51475735350`: failure (incorrect membership-index test expectation on Linux and Windows).
  - #30 run `51400421023`: action_required; no test job evidence.
  - #22 run `51342971842`: action_required; no test job evidence.
- Main source inspected: workspace manifests, `core/src/{lib,config,walk,decode,hash,exact,matcher,pixel,group,group_store,scan,cache,export,platform}`, `app/src/{main,scan_worker}`, `cli/src/{main,scan,bench}`, `testkit`, CI workflow.
- Repository docs inspected: `PROJECT_STATE.md`, `README.md`, `CLAUDE.md`, `docs/{SPEC,STATUS,ROADMAP,ARCHITECTURE,DECISIONS,BENCH}.md`, `docs/WINDOWS-UI-CHECKLIST.md`.
- Full branch inventory: 50 refs; all 9 open PR diffs inspected; branch compare results recorded in §6.

## 10. Giới hạn của kết luận

- Không truy cập dữ liệu ảnh thật trên ổ E:; không thể xác nhận chất lượng tìm trùng trên thư viện 40k ảnh.
- Không mở GUI Windows trực tiếp; chỉ xác nhận CI Windows build/test/artifact.
- Không chạy lại cargo trong môi trường local của audit; các kết quả test được trích từ GitHub Actions logs có run ID cụ thể.
- Branch/PR/CI có thể thay đổi sau thời điểm 2026-12-24; trước khi thực hiện task tiếp theo phải refresh main SHA, branch heads, PR state và CI.
