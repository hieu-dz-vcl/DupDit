# Trạng thái dự án

Cập nhật lần cuối: 2026-12-23, kết thúc session 1 (lập kế hoạch).

## Đang ở đâu

- **Milestone hiện tại: M0 (Khởi tạo), chưa bắt đầu code.**
- Session 1 chỉ làm tài liệu: `CLAUDE.md`, `docs/SPEC.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/DECISIONS.md`, `docs/STATUS.md`, README, `.gitignore`. Chưa có `Cargo.toml`, chưa có dòng code nào.
- Repo: https://github.com/hieu-dz-vcl/DupDit (public, nhánh `main`). Push từ cloud đã thử và hoạt động.

## Việc tiếp theo (làm theo thứ tự)

1. **M0**: dựng Cargo workspace 4 crate (`core`, `testkit`, `cli`, `app`), `rust-toolchain.toml`, `rustfmt.toml`, khung `core` (`ScanConfig`, `HASH_VERSION`, trait `Platform` + stub, kiểu dữ liệu ARCHITECTURE mục 3). Chi tiết ở ROADMAP M0.
2. **M0**: viết `.github/workflows/ci.yml` (ubuntu: fmt, clippy, test; windows: build, test, upload artifact `dupdit-app.exe`). Sau khi push, kiểm tra CI có xanh không. Nếu `gh` hoặc công cụ GitHub trong session không đọc được kết quả CI, nhờ người dùng dán log hoặc ảnh chụp.
3. Sang **M1a** (`testkit`), rồi **M1b**, **M1c**... theo ROADMAP.

Gợi ý nhịp: session 2 làm trọn M0 và M1a; session 3 làm M1b và M1c; v.v. Điều chỉnh theo thực tế.

## Việc cần người dùng

- Chưa có việc nào ngay. Sau M0, nhờ tải artifact `dupdit-app.exe` từ trang Actions và xác nhận mở ra cửa sổ trống trên Windows.
- Sau này sẽ cần hỏi: repo public hay private, giấy phép, có phát cho người khác không (ADR-015); mặc định Move/Copy ở SPEC mục 6; có cần HEIC không.

## Môi trường cloud đã kiểm tra (session 1)

- `cargo` và `rustc` 1.97.0 stable, máy x86_64 2 nhân, còn dư đĩa. crates.io truy cập được (`cargo search` chạy).
- `rustup target add x86_64-pc-windows-gnu` **thất bại**: `static.rust-lang.org` bị proxy chặn (HTTP 403). Nghĩa là không kiểm tra biên dịch code `cfg(windows)` được trên cloud; chỉ CI GitHub Actions làm được. Không tìm cách vòng qua.
- Git: clone/push tới repo này hoạt động. Có hai dòng cảnh báo vô hại khi push (`push negotiation failed`, `repository moved` do khác hoa/thường tên repo). Commit cuối của session 1 trên `main` xem `git log`.
- Dữ liệu thật của người dùng không truy cập được; chỉ dùng ảnh mẫu từ `testkit`.

## Vấn đề, rủi ro đang treo

- **Dung lượng cache `gray256`**: chưa biết thực tế (có thể vài GB cho 40.000 ảnh). Đo ngay ở M1c rồi quyết định phương án (ARCHITECTURE mục 6).
- **Gõ tiếng Việt trong egui trên Windows** chưa kiểm chứng; có thể buộc đổi thư viện giao diện (ADR-002). Thử sớm ở M2.
- **AVIF** có thể khó build trên Windows (ADR-011).
- **Gom nhóm gia tăng và `group_batch`** có thể cho kết quả khác nhau ở các ca biên; quyết định bước "settle" ở M1e (ARCHITECTURE mục 7).
- **Ngưỡng so khớp** (10, 4×, 8.5) mới chỉ dựa trên ảnh mẫu tự tạo; cần dữ liệu thật ở M7.

## Nhật ký session

| Session | Ngày | Việc đã làm |
|---|---|---|
| 1 | 2026-12-22/23 | Tạo repo, kiểm tra truy cập/push. Đọc `DupScanner_SPEC.html`. Viết toàn bộ tài liệu định hướng (CLAUDE.md, SPEC, ARCHITECTURE, ROADMAP, DECISIONS, STATUS). Kiểm tra môi trường Rust trên cloud. |
