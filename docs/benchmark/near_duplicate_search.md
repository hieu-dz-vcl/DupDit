# Benchmark matching phiên bản cùng ảnh

Status: protocol mới theo ADR-020. Chưa có corpus gán nhãn hoặc ngưỡng production được xác nhận.

## Mục tiêu

Đánh giá một pipeline thống nhất: decode + normalize → pHash tìm ứng viên → SSIM xác minh → gom nhóm trực tiếp theo ảnh chuẩn.

Không benchmark nhiều chế độ hash như các lựa chọn sản phẩm. Không lấy exact duplicate theo byte làm mục tiêu hoặc metric matching.

## Dataset

Tạo corpus riêng tư, lưu ảnh cục bộ; Git chỉ chứa manifest ẩn danh và số liệu tổng hợp. Không commit bytes ảnh, tên file gốc, đường dẫn tuyệt đối hoặc thông tin nhận dạng.

Positive pairs phải là các phiên bản từ cùng ảnh nguồn:
- Nén JPEG qua nhiều mức/chuyển mã nhiều lần.
- Resize/giảm độ phân giải ở nhiều tỷ lệ.
- Chuyển đổi JPG, PNG, WebP và các định dạng được hỗ trợ.
- Kết hợp resize + recompression + format conversion như chuỗi upload/download thực tế.

Hard negatives:
- Ảnh khác nội dung nhưng cùng chủ thể.
- Bố cục, góc chụp, màu sắc, texture hoặc pattern gần giống.
- Ảnh khác nhau có cấu trúc thị giác tương tự.

Easy negatives: ảnh rõ ràng không liên quan. Uncertain: provenance không đủ rõ; loại khỏi headline metrics.

Không gán positive cho ảnh bị crop, thêm watermark/chữ, đổi màu có chủ ý hoặc chỉnh sửa nội dung; các trường hợp này ngoài phạm vi hiện tại.

Chia development, validation và held-out test theo ảnh nguồn/bộ sưu tập nguồn, không chia các biến thể của cùng ảnh sang nhiều split. Đóng băng held-out labels trước khi tuning.

## Manifest

- `images.csv`: `image_id,relative_path,sha256,width,height,format,source_image_id,variant_family,split`.
- `pairs.csv`: `pair_id,left_image_id,right_image_id,label,case_family,split,annotation_note`.

Allowed labels: `positive`, `hard_negative`, `easy_negative`, `uncertain`.
Paths relative to corpus root; ID ngẫu nhiên; mapping ID ↔ file gốc chỉ lưu riêng trên máy.

## Pipeline và tham số cần đánh giá

- Normalize: EXIF Orientation, alpha/background, color space, aspect ratio và kích thước đầu vào SSIM.
- pHash: kích thước fingerprint, radius Hamming, candidate index.
- SSIM: implementation, channel/luminance choice, window/scale, threshold.
- Grouping: reference-based; mọi thành viên phải pass verifier với ảnh chuẩn.

Không chốt tham số bằng cảm tính. Bắt đầu với pHash + SSIM như một cấu hình duy nhất; chỉ thay đổi tham số trong thí nghiệm có ghi lại commit và dataset hash. Candidate index phải được đối chiếu với brute-force pHash trên subset để phát hiện lỗi bỏ sót do index.

## Metrics bắt buộc

Báo riêng development, validation, held-out test:
- Candidate recall = positive pairs được pHash candidate retrieval tìm thấy / tổng positive pairs.
- Final recall = positive pairs được SSIM chấp nhận / tổng positive pairs.
- Hard-negative false-positive rate = hard negatives bị SSIM chấp nhận / tổng hard negatives.
- Easy-negative false-positive rate riêng.
- TP/FP/FN/TN dạng số đếm, không chỉ phần trăm.
- Candidate pairs/image, số lần SSIM, thời gian decode/normalize, pHash, candidate search, SSIM, tổng thời gian và peak RSS.
- Pairwise precision/recall, invalid group merges, split errors, transitive-only memberships.

Không lấy candidate recall thay cho final recall. Không báo một điểm accuracy chung che khuất false positives trên hard negatives.

## Acceptance gates

1. Held-out positive recall đạt mục tiêu đã được người dùng duyệt; không tự đặt ngưỡng nghiệm thu.
2. Hard-negative false-positive merges phải bằng 0 để được đề xuất release; điều tra từng lỗi.
3. Báo candidate recall và final recall riêng.
4. Grouping reference-based, không có thành viên nào không khớp trực tiếp ảnh chuẩn.
5. Lặp lại được; ghi commit SHA, config, dataset manifest SHA-256, máy, thời gian và peak RAM.
6. Không tuyên bố pHash + SSIM đã tốt hơn AllDup hoặc đã đạt yêu cầu nếu chưa có benchmark so sánh trên cùng corpus.

## Báo cáo mỗi lần chạy

- Ngày, CPU/RAM/OS, commit SHA, build profile.
- Dataset manifest SHA-256, split, số ảnh/cặp positive/hard-negative/easy-negative.
- Normalize config, pHash config, SSIM implementation/threshold.
- TP/FP/FN/TN; candidate recall; final recall; hard-negative FPR.
- Candidate count, verifier count, thời gian từng giai đoạn, peak RSS.
- Các pair ID lỗi và nguyên nhân.
- Kết luận: reject / investigate / eligible for further validation.

## Giới hạn hiện tại

Repo chưa có corpus ảnh thật đã gán nhãn. Protocol này chỉ định cách đánh giá; chưa có số liệu chứng minh ngưỡng hoặc chất lượng matching.
