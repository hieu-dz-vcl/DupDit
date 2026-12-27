# Nhật ký quyết định (ADR)

Mỗi quyết định có trạng thái: **Chốt** (người dùng đã nói rõ hoặc là ràng buộc cứng), **Tạm** (mặc định hợp lý, có thể đổi khi có bằng chứng; đổi thì thêm mục mới, đừng sửa lặng lẽ). Thêm quyết định mới ở cuối, đánh số tiếp.

## ADR-001. Viết bằng Rust, Windows 10/11 64-bit, một file .exe portable
Trạng thái: **Chốt** (người dùng, SPEC mục 3). Lý do: tốc độ là ưu tiên số 1, không cần cài đặt. Cài đặt lưu cạnh file `.exe`.

## ADR-002. Giao diện egui/eframe
Trạng thái: **Tạm** (SPEC ghi "đề xuất"). Lý do: thuần Rust, không cần WebView2, vẽ trực tiếp nên ảo hóa danh sách và thay đổi cuộn tinh vi dễ kiểm soát. Rủi ro: gõ tiếng Việt Telex qua IME trên Windows và font dự phòng cho tên file. **Điểm đảo quyết định**: cuối M2, nếu người dùng thử mà gõ tiếng Việt hoặc hiệu năng không đạt thì chuyển sang Slint hoặc Tauri trước khi làm M3. Vì vậy `core` tuyệt đối không phụ thuộc GUI.

## ADR-003. Cargo workspace 4 crate: core, testkit, cli, app
Trạng thái: **Tạm**. `core` chứa toàn bộ logic và chạy test được trên Linux (môi trường cloud không cài được target Windows). `cli` để test tự động và đo tốc độ. `testkit` dùng chung cho test/bench. `app` chỉ là giao diện.

## ADR-004. (Đã thay thế) Đặc trưng dHash từ ảnh xám 256×256
Trạng thái: **Bị thay thế bởi ADR-020**. Thiết kế dHash64/dHash256 và xác minh theo khối không còn là hướng matching được yêu cầu.

## ADR-005. (Đã thay thế) Tìm ứng viên bằng dHash/popcount
Trạng thái: **Bị thay thế bởi ADR-020**. Không tiếp tục mở rộng chỉ mục dHash; candidate retrieval mới dựa trên pHash và phải đo recall.

## ADR-006. Gom nhóm theo ảnh chuẩn, không bắc cầu
Trạng thái: **Chốt** (SPEC 4.6). Mọi thành viên xác minh trực tiếp với ảnh chuẩn. Quét ngầm gặp ảnh tốt hơn thì đổi ảnh chuẩn và xác minh lại cả nhóm. Có `group_batch` làm bản chuẩn đối chiếu cho gom nhóm gia tăng.

## ADR-007. Cache SQLite khóa theo (đường dẫn, dung lượng, ngày sửa)
Trạng thái: **Chốt** về hướng (SPEC 4.3), chi tiết lược đồ **Tạm**. Ghi theo lô vài chục file để tắt đột ngột vẫn tiếp tục được. Đường dẫn lưu BLOB (`OsStr::as_encoded_bytes`) để không mất ký tự lạ trên Windows.

## ADR-008. Một luồng sở hữu GroupStore, giao tiếp bằng kênh sự kiện
Trạng thái: **Tạm**. Không dùng khóa chia sẻ giữa tầng quét và giao diện. Tầng quét phát `ScanEvent` qua kênh có giới hạn; UI rút kênh mỗi khung hình. Bảo đảm "giao diện không bao giờ đứng" (SPEC 5.2).

## ADR-009. Tài liệu trong repo là bản chuẩn để code theo
Trạng thái: **Chốt**. Bản HTML trong claude.ai Project "dupdit" là bản gốc đọc cho người; `docs/SPEC.md` là bản cô đọng cho Agent. Người dùng nói khác trong chat thì sửa `docs/SPEC.md`. Lý do: mỗi session mới là chat mới, phải đọc được mọi thứ chỉ từ repo.

## ADR-010. Chữ trên giao diện tiếng Việt, riêng 5 nhãn nút theo đặc tả giữ tiếng Anh
Trạng thái: **Chốt** (SPEC mục 5.1 và hình minh họa). `Delete selected`, `Move selected`, `Copy selected`, `Open in folder`, `Open in app`. Tên mã và comment: tiếng Anh.

## ADR-011. AVIF là tùy chọn cho tới khi build được sạch
Trạng thái: **Tạm**. SPEC liệt kê `.avif` nhưng giải mã AV1 thường kéo theo phụ thuộc C (như dav1d), có thể làm hỏng build trên Windows CI. Làm ở M1c: thử bật qua feature của crate `image`; nếu build ổn thì bật mặc định, nếu không thì tách thành cargo feature `avif` và ghi rõ trong README. Không chặn các việc khác.

## ADR-012. Delete mặc định vào Thùng rác, xóa vĩnh viễn là lựa chọn riêng
Trạng thái: **Đề xuất trong SPEC, coi như Chốt** vì an toàn. Ổ mạng không có Thùng rác thì báo rõ trước khi xóa.

## ADR-013. EXIF Orientation áp dụng lên ma trận 256×256 sau khi thu nhỏ
Trạng thái: **Tạm**. Trung bình theo vùng giao hoán với lật/chuyển vị, nên kết quả giống hệt xoay ảnh nguồn trước rồi thu nhỏ nhưng rẻ hơn nhiều, và giải mã theo luồng không cần biết chiều xoay trước. `width`/`height` lưu lại đã hoán đổi cho Orientation 5 đến 8.

## ADR-014. Phát triển trên nhánh riêng, chỉ gộp sau khi kiểm tra
Trạng thái: **Chốt theo yêu cầu người dùng ngày 2026-12-23**. Mỗi đợt phát triển bắt đầu từ `main` mới nhất trên một nhánh riêng; commit nhỏ, rõ nghĩa; không sửa trực tiếp `main`. Chỉ gộp sau khi review và CI xanh. CI Windows là nơi duy nhất biên dịch được code `cfg(windows)` (môi trường cloud không có target Windows).

## ADR-015. Repo public tạm thời
Trạng thái: **Tạm / câu hỏi mở**. Người dùng đã tạo repo public. SPEC mục 9 hỏi dùng cá nhân hay phát cho người khác, ảnh hưởng tới public/private, giấy phép, ký số. Hỏi lại người dùng trước M6 (phát hành). Trong lúc này không commit dữ liệu thật hay đường dẫn riêng tư.

## ADR-016. Dùng backend `glow` cho `eframe 0.38`
Trạng thái: **Tạm**. Dùng `default-features = false` với `glow`, `clipboard`, `default_fonts`, `links`, `system_fonts`, `wayland`, `x11` thay cho `wgpu` mặc định. Lý do: biên dịch nhanh hơn nhiều, kích thước file `.exe` nhỏ hơn, và tránh sự cố driver Vulkan/DX12 trên máy Windows cũ. Lưu ý `eframe 0.38` đổi `App::update` thành `App::ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)`.

## ADR-017. Dùng `walkdir` thay cho `jwalk` và `ignore`
Trạng thái: **Tạm**. Trên crates.io, `jwalk 0.9.0` thông báo chuyển sang `dua-core`; còn `ignore` hướng tới lọc `.gitignore` vốn không dùng ở DupDit. `walkdir 3.1` đơn giản, ổn định, kiểm soát trực tiếp `follow_links(false)`, `filter_entry` theo danh sách `excluded_dirs` không phân biệt hoa thường và bỏ qua reparse point (symlink/junction). Nếu sau này benchmark cho thấy liệt kê thư mục là nút thắt trên SSD thì sẽ cân nhắc duyệt song song.


## ADR-018. Giới hạn dung lượng ảnh 200 MiB
Trạng thái: **Chốt theo yêu cầu người dùng ngày 2026-12-23**. DupDit chỉ xử lý file ảnh có dung lượng không vượt quá 200 MiB (209.715.200 byte). File lớn hơn phải được bỏ qua an toàn và ghi đường dẫn cùng lý do vào `skipped.txt`; lượt quét tiếp tục bình thường. Không đặt giới hạn megapixel cố định. Vẫn giữ ngân sách RAM cho worker và toàn ứng dụng, nhưng không đầu tư streaming decoder chuyên biệt hoặc hỗ trợ BigTIFF nhiều GB chỉ để xử lý ảnh cực lớn. Lý do: tập trung vào ảnh thực tế thường gặp, giảm độ phức tạp và rủi ro bộ nhớ.

## ADR-019. Không cần bước settle riêng cho GroupStore
Trạng thái: **Chốt** sau M1e. `GroupStore` cập nhật gia tăng bằng cách rebuild snapshot từ batch builder ngay khi mutation có thể ảnh hưởng nhóm. Vì vậy kết quả gia tăng luôn đối xứng với `group_batch` và không cộng dồn sai bắc cầu. Một bước settle cuối thêm sẽ tăng chi phí nhưng không bổ sung trạng thái chính xác; nếu benchmark tương lai phát hiện rebuild gây tắc UI/scan thì tối ưu bằng diff và giữ batch builder làm oracle, không thay đổi API hay kết quả.

## ADR-020. Matching tập trung tìm các phiên bản của cùng một ảnh bằng pHash + SSIM
Trạng thái: **Chốt về mục tiêu và hướng kiến trúc; ngưỡng còn chờ benchmark** (người dùng xác nhận ngày 2026-12-27).

- Mục tiêu duy nhất: tìm các phiên bản của cùng một ảnh sau upload/download qua nền tảng, nén lại, giảm độ phân giải/resize và chuyển đổi định dạng.
- Không cần chức năng tìm file trùng 100% theo byte; không coi exact hash, same-pixel hay nhiều chế độ hash là mục tiêu sản phẩm.
- Pipeline thống nhất: decode + normalize → pHash candidate retrieval → SSIM verification → reference-based grouping.
- pHash chỉ tìm ứng viên; SSIM xác minh. Không ghép chỉ dựa trên pHash.
- Không nhắm tới crop, watermark, thêm chữ, đổi màu có chủ ý, chỉnh sửa nội dung hoặc ảnh chỉ cùng chủ thể/bố cục.
- Kích thước chuẩn hóa, pHash radius, SSIM threshold và cách tính SSIM chưa được chốt bằng con số. Phải đo trên positive pairs và hard negatives, báo candidate recall, final recall và hard-negative false-positive rate trước khi triển khai/nghiệm thu.
- Các module exact/SamePixels và dHash verifier hiện có trong code là phần triển khai cũ; không mở rộng chúng. Việc gỡ bỏ/đơn giản hóa code cũ là công việc riêng, sau khi xác nhận đường chạy mới và tránh phá các thao tác an toàn/cache không liên quan.
