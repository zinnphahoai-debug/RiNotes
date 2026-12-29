# RiNotes

Ứng dụng ghi chú nổi thuần Windows viết bằng **Rust** — siêu nhẹ (~655 KiB, không Electron/WebView2), hỗ trợ gõ tiếng Việt chuẩn (UniKey/EVKey), luôn nổi trên các ứng dụng khác và tích hợp giao diện quản lý theo phong cách **Windows Sticky Notes**.

## Tính năng chính

- **Nhiều tờ ghi chú nổi độc lập:** Mở nhiều ghi chú cùng lúc ở các vị trí và kích thước khác nhau trên màn hình, mặc định luôn nổi trên các ứng dụng khác (`WS_EX_TOPMOST`) và không làm rối thanh Taskbar (`WS_EX_TOOLWINDOW`).
- **Tờ giấy pastel có ghim tối giản:** 5 màu pastel đồng bộ (Vàng kem, Xanh dương, Xanh mint, Hồng pastel, Trắng) kèm trình soạn thảo `RichEdit` gốc hỗ trợ gõ tiếng Việt, thanh cuộn dọc và tự động lưu an toàn.
- **Thu thành bong bóng nổi riêng cho từng ghi chú:**
  - Chủ động bấm nút bong bóng trên góc tờ note (hoặc bấm đúp mép trên) để thu tờ đó thành **bong bóng tròn `48×48` DIP** mang màu của ghi chú và logo **RiNotes**.
  - **Tự động ẩn thông minh:** Khi đang làm việc trên ứng dụng khác che vùng ghi chú và không tương tác đủ thời gian cài đặt (`5 / 15 / 30 / 60` phút hoặc tùy chỉnh `1–1440` phút), ghi chú tự thu thành bong bóng riêng; khi thu nhỏ hết ứng dụng hoặc vùng note trống liên tục **1.5 giây**, ghi chú tự hiện lại mà không cướp focus.
- **Giao diện Quản lý & Cài đặt (Direct2D + DirectWrite):**
  - Bố cục 1 cột gọn gàng theo phong cách **Windows Sticky Notes**: tạo mới nhanh (`+`), tìm kiếm trực tiếp (`Ctrl+F`), bộ lọc trạng thái (`Tất cả / Mở / Bong bóng / Ẩn`), nút Ẩn/Hiện toàn cục thông minh.
  - Trên từng thẻ có trực tiếp **chấm đổi 5 màu pastel** và **nút icon Mắt (Ẩn/Hiện đơn lẻ)** ở góc dưới phải.
- **Khởi động cùng Windows (không cần Admin):** Tự mở lại các ghi chú đang ghim khi bật máy để nhắc việc ngay lập tức (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
- **Lưu trữ cục bộ an toàn (Portable-first):** Lưu tại `data/notes.json` và `data/settings.json` (tự chuyển `%LOCALAPPDATA%\RiNotes` nếu thư mục chỉ đọc), ghi nguyên tử chống hỏng file và tự sao lưu `.bak.<timestamp>` nếu file bị lỗi.

## Tải về & Sử dụng

1. Tải file `rinotes.exe` mới nhất tại mục **[Releases](https://github.com/zinnphahoai-debug/RiNotes/releases)**.
2. Mở trực tiếp `rinotes.exe` (không cần cài đặt). Biểu tượng **RiNotes** sẽ xuất hiện ở khay hệ thống (góc dưới bên phải màn hình).

## Kiến trúc mã nguồn

```text
RiNotes/
└── crates/
    ├── core/       # Logic thuần Rust (KHÔNG phụ thuộc Windows): model, settings, store, geometry, autohide, debounce
    ├── platform/   # Dịch vụ Win32: lưu file nguyên tử, single-instance, màn hình/cửa sổ, startup registry, khay hệ thống
    ├── ui/         # Giao diện Win32: tờ note nổi có ghim (GDI + RichEdit) & Quản lý/Cài đặt (Direct2D + DirectWrite)
    └── app/        # File thực thi mỏng + build.rs nhúng icon .ico chuẩn Windows
```

## Tự biên dịch từ mã nguồn

Yêu cầu: Windows 10/11 (x86_64) và Rust toolchain MSVC (`rustc 1.101+`, edition 2024).

```powershell
# Chạy toàn bộ unit test
cargo test --workspace

# Kiểm tra clippy (cấm mọi khối unsafe chưa giải thích SAFETY)
cargo clippy --workspace --all-targets -- -D warnings

# Build bản Release tối ưu (LTO fat)
cargo build --release
```

File chạy sẽ được xuất tại `target\release\rinotes.exe`.
