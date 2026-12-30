# DupDit

Phần mềm Windows (viết bằng Rust) tìm **các phiên bản của cùng một ảnh** trên ổ cứng lớn. Chọn thư mục để quét, DupDit gom các ảnh cùng nội dung thành nhóm, mỗi nhóm hiện thành một dòng ảnh nằm ngang để so sánh. Bạn tick ảnh thừa rồi bấm **Delete selected**, **Move selected** hoặc **Copy selected**.

DupDit tập trung nhận diện ảnh cùng nguồn sau khi upload/download, nén lại, giảm độ phân giải hoặc chuyển đổi định dạng. Hướng matching là pHash tìm ứng viên + SSIM xác minh, không phải tìm file trùng 100% theo byte.

Mục tiêu: nhanh, một file `.exe` không cần cài, quét ngầm (nhóm nào tìm thấy hiện ngay), xử lý được ảnh có độ phân giải rất cao, và an toàn: quét chỉ đọc, chỉ xóa/dời/copy khi bạn bấm nút trên ảnh đã tick.

**Trạng thái: đang phát triển.** Core pHash + SSIM đã có và GUI worker đang dùng pipeline này để tìm các phiên bản cùng ảnh. Kết quả GUI hiện được công bố sau khi matcher xử lý xong cả lượt quét; cập nhật trực tiếp khi quét, thao tác Delete/Move/Copy, tích hợp CLI và đóng gói phát hành vẫn chưa hoàn tất. Xem [docs/STATUS.md](docs/STATUS.md) và [docs/ROADMAP.md](docs/ROADMAP.md).

## Build và kiểm thử

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p dupdit-cli -- exact <thư_mục...>
```

## Tài liệu

- [docs/STATUS.md](docs/STATUS.md): đang ở đâu, việc tiếp theo
- [docs/ROADMAP.md](docs/ROADMAP.md): các milestone và tiêu chí hoàn thành
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): kiến trúc, dữ liệu, luồng chạy
- [docs/SPEC.md](docs/SPEC.md): đặc tả sản phẩm
- [docs/DECISIONS.md](docs/DECISIONS.md): nhật ký quyết định
- [CLAUDE.md](CLAUDE.md): hướng dẫn cho Claude khi làm việc trong repo này
