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

Repo chưa có corpus ảnh thật đã gán nhãn. Protocol này chỉ định cách đánh giá; chưa có số liệu chứng minh ngưỡng hoặc chất lượng matching. Hướng dẫn PowerShell hiện tại dùng `dupdit scan` một lần cho mỗi cặp; đây là runner pairwise thủ công, không phải benchmark toàn thư viện và không đo đầy đủ từng giai đoạn/peak RSS. Nhánh `feat/matching-benchmark-harness` bổ sung `dupdit bench-match`, nhưng chưa nằm trên main tại snapshot này.


## Thực hành trên dữ liệu thật (Windows / PowerShell 7)

Chạy từ thư mục gốc repo. Chỉ đưa **CSV template** lên Git; ảnh, CSV đã điền và báo cáo phải nằm ngoài repo.

1. Tạo workspace riêng ngoài Git, rồi copy template:

```powershell
$Work = Join-Path $env:USERPROFILE 'DupDit-private-benchmark'
New-Item -ItemType Directory -Force "$Work\images" | Out-Null
Copy-Item .\docs\benchmark\images.template.csv "$Work\images.csv"
Copy-Item .\docs\benchmark\pairs.template.csv "$Work\pairs.csv"
```

2. Chép ảnh thật vào `$Work\images` (giữ nguyên file nguồn ở nơi cũ). Trong `images.csv`, thêm một dòng cho mỗi ảnh:
   - `image_id`: ID ngẫu nhiên, không dùng tên file làm ID.
   - `relative_path`: đường dẫn tương đối bên trong thư mục `images`, ví dụ `set-a\img-001.jpg`.
   - `source_project_id` và `source_image_id`: bí danh ngẫu nhiên; cùng ảnh nguồn dùng cùng `source_image_id`. Không điền tên dự án, tài khoản hay ID thật.
   - `variant_family`: `original`, `jpeg_recompress`, `resize`, `format_convert` hoặc `combined`; `split`: `development`, `validation` hoặc `test`.
   - Có thể điền `sha256`, `width`, `height`, `format` để truy vết corpus; evaluator bên dưới chỉ cần `image_id` và `relative_path`.

3. Gán cặp trong `pairs.csv`:
   - **positive**: hai file có cùng `source_image_id`, khác phiên bản do resize, nén JPEG, đổi JPG/PNG/WebP hoặc kết hợp các bước upload/download.
   - **hard_negative**: hai ảnh khác nội dung nhưng dễ nhầm — cùng chủ thể, bố cục/góc chụp, màu, texture hoặc pattern. Dùng `case_family` để ghi loại bẫy.
   - Dùng `easy_negative` cho ảnh không liên quan; `uncertain` nếu không xác minh được provenance (không tính vào ba metric chính).
   - Không gán positive cho crop, watermark, chữ thêm, đổi màu có chủ ý hoặc chỉnh sửa nội dung.
   - Chia `development/validation/test` theo **ảnh nguồn hoặc bộ sưu tập nguồn**, không để biến thể của cùng ảnh lọt sang nhiều split. Giữ test riêng, không dùng để chỉnh ngưỡng.

4. Đo từng cặp bằng đúng lệnh scan pHash + SSIM hiện có. Script tạo thư mục tạm chỉ chứa hai ảnh của một cặp, nên số candidate là 0/1; nó không upload hay sửa ảnh gốc. Chạy nguyên khối sau từ repo root:

```powershell
$ErrorActionPreference = 'Stop'
$Work = Join-Path $env:USERPROFILE 'DupDit-private-benchmark'
$Corpus = [IO.Path]::GetFullPath((Join-Path $Work 'images'))
$Prefix = $Corpus.TrimEnd('\') + '\'
$Images = Import-Csv (Join-Path $Work 'images.csv')
$Pairs = Import-Csv (Join-Path $Work 'pairs.csv')
$ById = @{}

foreach ($image in $Images) {
    if ([string]::IsNullOrWhiteSpace($image.image_id) -or
        [string]::IsNullOrWhiteSpace($image.relative_path)) {
        throw 'Mỗi ảnh cần image_id và relative_path.'
    }
    if ([IO.Path]::IsPathRooted($image.relative_path)) {
        throw "relative_path phải tương đối: $($image.image_id)"
    }
    $full = [IO.Path]::GetFullPath((Join-Path $Corpus $image.relative_path))
    if (-not $full.StartsWith($Prefix, [StringComparison]::OrdinalIgnoreCase) -or
        -not (Test-Path -LiteralPath $full -PathType Leaf)) {
        throw "Ảnh không tồn tại hoặc nằm ngoài corpus: $($image.image_id)"
    }
    if ($ById.ContainsKey($image.image_id)) { throw "image_id bị lặp: $($image.image_id)" }
    $ById[$image.image_id] = $full
}

$Results = foreach ($pair in $Pairs) {
    if ($pair.label -notin @('positive','hard_negative','easy_negative','uncertain')) {
        throw "label không hợp lệ ở pair $($pair.pair_id)"
    }
    if (-not $ById.ContainsKey($pair.left_image_id) -or
        -not $ById.ContainsKey($pair.right_image_id)) {
        throw "Pair $($pair.pair_id) tham chiếu image_id không tồn tại."
    }

    $Temp = Join-Path ([IO.Path]::GetTempPath()) ("dupdit-pair-" + [guid]::NewGuid())
    New-Item -ItemType Directory $Temp | Out-Null
    try {
        $LeftExt = [IO.Path]::GetExtension($ById[$pair.left_image_id])
        $RightExt = [IO.Path]::GetExtension($ById[$pair.right_image_id])
        Copy-Item -LiteralPath $ById[$pair.left_image_id] -Destination (Join-Path $Temp ("left" + $LeftExt))
        Copy-Item -LiteralPath $ById[$pair.right_image_id] -Destination (Join-Path $Temp ("right" + $RightExt))
        $OutCsv = Join-Path $Temp 'groups.csv'
        $Log = (& cargo run --quiet --release -p dupdit-cli -- scan $Temp --csv $OutCsv 2>&1 | Out-String)
        $Exit = $LASTEXITCODE
        if ($Exit -ne 0) { throw "scan lỗi ở pair $($pair.pair_id):`n$Log" }

        # "pHash" là phần ASCII ổn định trong dòng thống kê; CSV cho biết SSIM đã chấp nhận hay chưa.
        $CandidateLine = [regex]::Match($Log, 'pHash:\s*(\d+)\s*cặp')
        if (-not $CandidateLine.Success) { throw "Không đọc được candidate count ở pair $($pair.pair_id):`n$Log" }
        $Candidate = [int]$CandidateLine.Groups[1].Value
        $Members = @(Import-Csv $OutCsv | Where-Object { $_.role -eq 'member' -and $_.reason -eq 'phash_ssim' })
        [pscustomobject]@{
            pair_id = $pair.pair_id
            split = $pair.split
            label = $pair.label
            candidate = [int]($Candidate -gt 0)
            final_match = [int]($Members.Count -gt 0)
        }
    }
    finally {
        Remove-Item -LiteralPath $Temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

$Results | Export-Csv (Join-Path $Work 'pair-results.csv') -NoTypeInformation -Encoding utf8
foreach ($split in ($Results | Select-Object -ExpandProperty split -Unique)) {
    $Rows = @($Results | Where-Object { $_.split -eq $split })
    $Pos = @($Rows | Where-Object { $_.label -eq 'positive' })
    $Hard = @($Rows | Where-Object { $_.label -eq 'hard_negative' })
    if ($Pos.Count -eq 0 -or $Hard.Count -eq 0) {
        Write-Warning "$split thiếu positive hoặc hard_negative; không đủ để báo đủ ba metric."
        continue
    }
    $CandidateHits = @($Pos | Where-Object candidate -eq 1).Count
    $FinalHits = @($Pos | Where-Object final_match -eq 1).Count
    $HardFalsePositives = @($Hard | Where-Object final_match -eq 1).Count
    [pscustomobject]@{
        split = $split
        positive_pairs = $Pos.Count
        candidate_recall_pct = [math]::Round(100 * $CandidateHits / $Pos.Count, 2)
        final_recall_pct = [math]::Round(100 * $FinalHits / $Pos.Count, 2)
        hard_negative_pairs = $Hard.Count
        hard_negative_fpr_pct = [math]::Round(100 * $HardFalsePositives / $Hard.Count, 2)
    }
}
```

Script cần PowerShell 7 và Rust/Cargo; lần chạy đầu sẽ build CLI. CLI có thể ghi `skipped.txt` vào **working directory hiện tại** nếu gặp file không xử lý được (theo hướng dẫn này là repo root); kiểm tra log đó và không commit dữ liệu riêng tư. Kết quả chi tiết nằm ở `$Work\pair-results.csv`; ba metric được in riêng cho từng split:
- **Candidate recall** = positive có `candidate=1` / tổng positive.
- **Final recall** = positive có `final_match=1` / tổng positive.
- **Hard-negative FPR** = hard negative có `final_match=1` / tổng hard negative.

Mỗi lần chạy scan chỉ chứa hai ảnh, do đó `candidate` phản ánh pHash retrieval và `final_match` chỉ tính member có `reason=phash_ssim` (đã qua SSIM). Member `byte_identical` bị loại khỏi final-match metric vì nhánh tối ưu byte-identical không phải phép xác minh SSIM; không dùng cặp byte-identical làm positive/hard-negative trong các metric pHash/SSIM. Đây là phép đo pairwise của pipeline hiện tại; nó không thay thế kiểm tra grouping trên các nhóm nhiều ảnh. Giữ `pair-results.csv`, ảnh và hai CSV đã điền ngoài Git; chỉ chia sẻ số liệu tổng hợp và ID đã ẩn danh.
