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
- **Lưu trữ cục bộ an toàn:** Lưu gọn bằng JSON tại `%LOCALAPPDATA%\RiNotes\` (`notes.json`, `settings.json`), tự động di trú dữ liệu cũ từ `data/` nếu có, ghi nguyên tử chống hỏng file và tự sao lưu `.bak.<timestamp>` nếu file bị lỗi.

## Tải về & Sử dụng

1. Tải **`RiNotes-Setup.exe`** mới nhất tại mục **[Releases](https://github.com/zinnphahoai-debug/RiNotes/releases)** (chỉ ~1.05 MB, cài không cần quyền Admin).
2. Chạy `RiNotes-Setup.exe` — bộ cài tự động:
   - Cài đặt vào `%LOCALAPPDATA%\Programs\RiNotes\rinotes.exe`
   - Tạo **biểu tượng ngoài Desktop** và trong **Start Menu / Windows Search**
   - Đăng ký vào **Installed Apps** (gỡ cài đặt chuẩn Windows)
   - Bật tự động khởi động cùng Windows
3. *(Tuỳ chọn)* Vẫn có thể tải lẻ `rinotes.exe` nếu muốn chạy trực tiếp không cài đặt.

## Kiến trúc mã nguồn

```text
RiNotes/
├── tools/package.ps1   # Build rinotes.exe + đóng gói bộ cài 1 file RiNotes-Setup.exe
└── crates/
    ├── core/           # Logic thuần Rust (KHÔNG phụ thuộc Windows): model, settings, store, geometry, autohide, debounce
    ├── platform/       # Dịch vụ Win32: lưu file nguyên tử + di trú AppData, single-instance, màn hình/cửa sổ, startup registry, khay hệ thống
    ├── ui/             # Giao diện Win32: tờ note nổi có ghim (GDI + RichEdit) & Quản lý/Cài đặt khóa kích thước (Direct2D + DirectWrite)
    ├── app/            # File thực thi mỏng + build.rs nhúng icon & VERSIONINFO
    ├── setup/          # Bộ cài đặt/gỡ cài đặt 1 file thuần Rust (tạo Desktop/Start Menu shortcut, Uninstall registry)
    └── winres/         # Tiện ích build dùng chung tạo tài nguyên Win32 .res (icon + VS_VERSIONINFO)
```

## Tự biên dịch & đóng gói từ mã nguồn

Yêu cầu: Windows 10/11 (x86_64) và Rust toolchain MSVC (`rustc 1.101+`, edition 2024).

```powershell
# Chạy toàn bộ unit test
cargo test --workspace

# Kiểm tra clippy (cấm mọi khối unsafe chưa giải thích SAFETY)
cargo clippy --workspace --all-targets -- -D warnings

# Build bản Release + đóng gói bộ cài RiNotes-Setup.exe
powershell -ExecutionPolicy Bypass -File tools/package.ps1
```

File chạy được xuất tại `target\release\rinotes.exe` và bộ cài tại `target\release\RiNotes-Setup.exe`.
