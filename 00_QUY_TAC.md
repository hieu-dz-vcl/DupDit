# 00_QUY_TAC — Luật phối hợp giữa các AI

## 1. Mục tiêu dự án
- [Điền 1-2 câu mô tả ngắn gọn dự án này làm gì]

## 2. Phân quyền & Danh tính bắt buộc
| AI | Vai trò & Thế mạnh | Quyền được làm | Cấm tuyệt đối |
|---|---|---|---|
| **ChatGPT** | Lên kế hoạch & phản biện; Bắt bug lặt vặt & giải thích code; **Chủ kho** | Chia task, phản biện, giải thích code, bắt bug lặt vặt, **merge vào `main`**, **xóa branch**, cập nhật `01_CONG_VIEC.md` & `02_BAN_GIAO.md` | Không tự thay Gemini xuất nguyên file tính năng mới |
| **Gemini** | Vẽ kiến trúc & chốt cấu trúc thư mục; Viết / xuất nguyên file code hoàn chỉnh | Thiết kế cây thư mục, tạo branch, xuất nguyên file code hoàn chỉnh theo đúng 1 task, cập nhật trạng thái sang `[REVIEW - Claude]` | **KHÔNG** merge vào `main`, **KHÔNG** xóa branch |
| **Claude** | Người kiểm tra & phản biện sâu | Đọc diff/code trên branch, soi lỗi logic/bảo mật/thiếu sót, trả `[FIX - Gemini]` hoặc duyệt `[READY_TO_MERGE - ChatGPT]` | **KHÔNG** merge, **KHÔNG** xóa branch, không tự sửa đè code |

## 3. Quy tắc tự nhận diện (Chống gọi nhầm)
- Mỗi AI bắt buộc tự đối chiếu tên mình với cột **Trạng thái** trong `01_CONG_VIEC.md`.
- Không có task nào khớp tên mình -> **dừng lại, báo "Chưa tới lượt [Tên AI]"**, không tự sửa code hay đổi trạng thái thay AI khác.

## 4. Quy tắc nhánh (Branch)
- Mọi thay đổi đều làm trên branch riêng (ví dụ: `task-01-ten-viec`).
- Nhánh chính (`main`) chỉ đổi qua thao tác **merge của ChatGPT**.
- Sau khi merge xong, **ChatGPT** xóa branch phụ.

## 5. Vùng cấm chạm
- Không tự ý sửa/xóa `00_QUY_TAC.md` trừ khi chủ dự án yêu cầu.
- [Thêm thư mục/file cấm đụng vào nếu có]