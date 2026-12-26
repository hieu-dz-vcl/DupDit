# Kế hoạch nâng cấp matching (đề xuất, chờ phê duyệt)

Phạm vi theo doc "Điều chỉnh mục tiêu phát triển DupDit – Matching": tìm các phiên bản của **cùng một ảnh** sau khi đổi định dạng, nén JPEG, resize. Ảnh bị crop, thêm chữ, watermark, đổi màu là ảnh khác. Chưa có thay đổi nào ở code matching production; nhánh `feat/matching-v2-bench` chỉ thêm công cụ đo (testkit, PDQ, index) chưa được nối vào scan.

## 1. Kiến trúc hiện tại có cần đổi không?

Khung giữ nguyên: decode → cache → candidate → verify → `GroupStore` không bắc cầu → `rank`. Cần đổi hai chỗ:

1. `decode` chỉ giữ `gray256`. Mọi màu sắc bị bỏ trước khi so khớp.
2. `verify_near` (matcher.rs) chỉ so độ sáng và không có cơ chế riêng cho ảnh ít chi tiết.

## 2. Thuật toán nào đang gây hạn chế? (suy ra từ code, CHƯA đo)

| Hạn chế | Căn cứ | Hậu quả dự đoán |
|---|---|---|
| Không có thông tin màu | `decode/*` đẩy từng dòng qua `row_to_gray` | Hai ảnh khác màu nhưng cùng độ sáng (đỏ/xanh lục cùng luma) có dHash64, dHash256 và khối 4×4 giống nhau, qua cả 3 cổng, bị gom nhóm. Ảnh màu và bản đen trắng cũng vậy. |
| Ảnh phẳng / ít chi tiết | dHash của ảnh phẳng là 0 (test `flat_image_has_zero_hashes`) | Mọi ảnh phẳng cùng một bucket, số cặp ứng viên tăng bậc hai; verify chỉ so độ sáng nên ảnh phẳng độ sáng gần nhau bị ghép. |
| Cổng dHash256 ≤ 40 bit cứng | `DEFAULT_DIST256_MULT = 4` | Có thể bỏ sót khi resize/nén mạnh; chưa có số liệu recall. |
| Chỉ một họ hash (dHash) | `matcher.rs` | Ảnh nén mạnh có thể rơi ngoài bán kính 10. PR #36 thêm pHash để mở rộng ứng viên nhưng chưa có số đo. |
| Không có ICC / alpha | `decode` coi giá trị là sRGB, alpha ghép nền trắng | Ảnh P3 so với bản sRGB có thể lệch màu sau này khi thêm kiểm tra màu. |

Nhóm chọn phiên bản tốt nhất: `rank::cmp_quality` xếp theo độ phân giải rồi dung lượng, đủ cho resize và định dạng. Chưa phân biệt nén JPEG mạnh với bản gốc cùng kích thước (dung lượng lớn hơn thường là bản tốt hơn nên phần lớn đã đúng).

## 3. Thay thế hay bổ sung

Bổ sung, không viết lại:

- **Chữ ký màu nhỏ** (ví dụ 16×16×3 trung bình theo vùng, tính cùng lúc với gray256 trong các decoder) lưu vào cache; verify thêm một cổng so sắc độ (Lab) để loại cặp khác màu. Đây là cách cắt đúng lỗi "trông giống nhưng khác nội dung/màu".
- **Cổng ảnh ít chi tiết**: ảnh có độ phức tạp thấp (PDQ quality < 50) không vào chỉ mục mờ; chỉ khớp qua BLAKE3 hoặc pixel giống hệt, còn lại là `Suspect`.
- **Hash thứ hai**: PDQ256 (đã cài thuần Rust trên `gray256`, kèm quality), với index MIH. pHash64 của PR #36 chỉ giữ làm đối chứng trong benchmark. Quyết định giữ hash nào dựa trên số đo, không dựa trên giả định.
- **Verify theo tầng, ra 3 kết quả** AutoMatch / Suspect / Reject. Chỉ AutoMatch mới tự gom nhóm.
- `dssim-core` chỉ thêm nếu benchmark cho thấy cổng khối + màu chưa đủ.

Bỏ khỏi phạm vi so với bản spec V2 cũ, vì doc mới loại crop/chỉnh sửa: chế độ Relaxed, biến thể xoay/lật của PDQ, so sánh theo vùng để bắt chỉnh sửa cục bộ.

## 4. Kiểm thử và tiêu chí đạt

Đã có (trên nhánh): `dupdit-gen-corpus` sinh bộ ảnh có nhãn kèm `images.csv`/`pairs.csv` theo `docs/benchmark/near_duplicate_search.md`: 461 ảnh mặc định, 258 cặp dương (resize, JPEG q95/70/30, WebP/TIFF/BMP, sáng/tương phản, EXIF xoay, ICC P3), 112 cặp âm khó (cùng bố cục khác nội dung, cùng màu chủ đạo, cảnh khác khung, sửa cục bộ 7%, màu vs xám, ảnh phẳng cùng độ sáng), 24 âm dễ, 24 mơ hồ.

Còn thiếu: harness `dupdit bench-match` đo riêng Stage 3 (candidate recall, số ứng viên/ảnh, thời gian, RAM) và Stage 4 (precision, recall, FP, FN), rồi đầu-cuối (nhóm, bất biến thứ tự). Cần chạy 3 cấu hình: main, PR #36, dHash64+PDQ256; và BK-tree vs MIH ở bán kính 31–32 trên 50k–100k hash.

Tiêu chí:
- Âm khó bị AutoMatch: 0.
- Ảnh ít chi tiết bị AutoMatch sai: 0.
- Candidate recall trên cặp dương không thấp hơn main; recall cuối không thấp hơn main hoặc có giải thích từng cặp mất.
- Xáo trộn thứ tự đầu vào cho nhóm y hệt; mọi thành viên đều xác minh trực tiếp với ảnh chuẩn.
- Tra cứu ứng viên dưới tuyến tính ở 100k ảnh; RAM đỉnh trong ngân sách.

## 5. Điểm cần anh quyết

1. Màu: đồng ý coi "ảnh màu vs bản đen trắng" và "cùng độ sáng khác màu" là ảnh khác (khớp doc mới) và thêm chữ ký màu vào decode/cache?
2. PNG trong suốt vs bản đã ghép nền trắng: coi là cùng ảnh (khác định dạng) hay chỉ `Suspect`? Spec cũ xếp vào âm khó; mình thấy nó gần "khác định dạng" hơn.
3. ICC: spec cũ xếp "P3 vs sRGB" vào âm khó, nhưng nếu cùng nội dung thì đó là cùng ảnh. Mình xếp cặp chuyển đúng profile là dương, cặp cùng byte khác tag là "mơ hồ". Cần anh xác nhận.
4. PDQ: mình tự cài trên `gray256` thay vì dùng crate `pdqhash` 0.1.1, vì crate đó kéo `image 0.23` (bản cũ song song với 0.25 đang dùng) và nhận ảnh full-size. Chưa đối chiếu số bit với crate đó; sẽ làm trong benchmark.

## 6. Kết quả đo đầu tiên (2026-12-26, bộ ảnh tổng hợp mặc định, release build)

Số thô: `docs/benchmark/baseline_2026-12-26_bench-match.txt`, `docs/benchmark/index_2026-12-26_bench-index.txt`. Chạy lại: `dupdit-gen-corpus <dir>` rồi `dupdit bench-match <dir>` và `dupdit bench-index`.

**Verify hiện tại (`verify_near`) là điểm yếu chính, không phải truy hồi ứng viên.**
- Candidate recall: 258/258 ở cả 3 cấu hình (main, PR #36, dHash64+PDQ256). Trên bộ này không phân biệt được hash nào tốt hơn; chưa nên thêm hash thứ hai chỉ vì recall ứng viên.
- Recall cuối chỉ 143/258. Mất hoàn toàn (0/12): brightness, contrast, ICC P3, và mọi biến thể của ảnh nền thưa trừ WebP lossless (JPEG, resize, brightness). `resize_half` ảnh thường 6/12. Nguyên nhân khả dĩ: cổng khối 4×4 `block_max = 8.5` nhạy với lệch sáng và với đường nét mảnh bị lệch khi nén/resize.
- Âm khó bị chấp nhận sai: 36/112. Gồm màu vs xám 12/12, PNG trong suốt vs nền trắng 12/12, đỏ vs lục cùng độ sáng 6/6, hai xám phẳng lệch 3 mức 6/6. Đúng dự đoán mục 2.
- Ảnh PDQ quality < 50: 51/461; cặp ứng viên giữa các ảnh này: 770/4599 (17%) dù chúng chỉ chiếm 11% ảnh, tức đúng chỗ gây bùng nổ ứng viên.

**Chỉ mục (256-bit, bán kính 31, 100k hash, đã so kết quả giống hệt):** MIH ~33 µs/truy vấn, vét cạn ~643 µs, BK-tree ~7 ms (self-join ước 3,3 s / 64 s / 699 s). MIH thắng rõ từ 10k trở lên; BK-tree thua cả vét cạn ở bán kính này.

**Hệ quả cho kế hoạch:** ưu tiên 1 là thay cổng khối bằng so sánh chịu được lệch sáng/nén (ví dụ chuẩn hóa độ sáng-tương phản trước khi so khối, hoặc dùng ngưỡng theo PDQ distance), cộng cổng màu và cổng ảnh ít chi tiết. PDQ và MIH để sau, chỉ cần khi quy mô lớn. Chưa đo trên ảnh thật; bộ tổng hợp phải được xem là bước đầu.
