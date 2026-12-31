# 01_CONG_VIEC — Bảng theo dõi tiến độ

## Quy ước trạng thái
- `[ARCH - Gemini]` → Chờ **Gemini** vẽ kiến trúc / chốt cấu trúc thư mục (sau đó chuyển `[TODO - Gemini]` hoặc bàn giao ChatGPT chốt task)
- `[TODO - Gemini]` → Chờ **Gemini** viết / xuất nguyên file code hoàn chỉnh trên branch mới
- `[REVIEW - Claude]` → Chờ **Claude** kiểm tra sâu trên branch
- `[FIX - Gemini]` → **Claude** (hoặc **ChatGPT**) phát hiện lỗi, trả về **Gemini** xuất lại file/sửa trên branch cũ
- `[BUGFIX - ChatGPT]` → Bug lặt vặt / cần giải thích code, giao **ChatGPT** xử lý nhanh (nếu cần sửa lớn thì đổi về `[FIX - Gemini]`)
- `[READY_TO_MERGE - ChatGPT]` → Đã đạt chuẩn, chờ **ChatGPT** bấm merge và xóa branch
- `[DONE]` → Đã merge vào `main` và đã xóa branch

## Danh sách công việc
| ID | Tên việc | Yêu cầu xong việc / Cấu trúc dự kiến | Branch | Trạng thái |
|---|---|---|---|---|
| T01 | [Ví dụ: Khung thư mục & trang chủ] | [Ví dụ: Chốt cây thư mục + xuất đủ file hoàn chỉnh] | `task-01-...` | `[ARCH - Gemini]` |
| T02 | ... | ... | ... | ... |