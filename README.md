# DupDit

DupDit là phần mềm Windows đang phát triển (viết bằng Rust), hướng tới việc tìm **các phiên bản của cùng một ảnh** trên ổ cứng lớn. Giao diện hiện cho phép chọn thư mục, quét và xem các nhóm ảnh cùng nội dung; thao tác Delete/Move/Copy chưa được bật.

DupDit tập trung nhận diện ảnh cùng nguồn sau khi upload/download, nén lại, giảm độ phân giải hoặc chuyển đổi định dạng. Hướng matching là pHash tìm ứng viên + SSIM xác minh, không phải tìm file trùng 100% theo byte.

Mục tiêu: nhanh, một file `.exe` portable, hiển thị nhóm ngay khi tìm thấy, xử lý ảnh độ phân giải rất cao và bảo đảm quét chỉ đọc. Các thao tác thay đổi file chỉ được thực hiện sau khi người dùng chủ động chọn ảnh và xác nhận.

**Trạng thái: đang phát triển.** Core pHash + SSIM đã có và GUI worker đang dùng pipeline này để tìm các phiên bản cùng ảnh. Kết quả GUI hiện được công bố sau khi matcher xử lý xong cả lượt quét; cập nhật trực tiếp khi quét, thao tác Delete/Move/Copy, tích hợp CLI và đóng gói phát hành vẫn chưa hoàn tất. Xem [docs/STATUS.md](docs/STATUS.md) và [docs/ROADMAP.md](docs/ROADMAP.md).

## Build và kiểm thử

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p dupdit-app
```

## Tài liệu

- [docs/STATUS.md](docs/STATUS.md): đang ở đâu, việc tiếp theo
- [docs/ROADMAP.md](docs/ROADMAP.md): các milestone và tiêu chí hoàn thành
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): kiến trúc, dữ liệu, luồng chạy
- [docs/SPEC.md](docs/SPEC.md): đặc tả sản phẩm
- [docs/DECISIONS.md](docs/DECISIONS.md): nhật ký quyết định
- [CLAUDE.md](CLAUDE.md): hướng dẫn cho Claude khi làm việc trong repo này
