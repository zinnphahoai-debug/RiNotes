# RiNotes

Ứng dụng ghi chú nổi thuần Windows viết bằng **Rust** — siêu nhẹ (không Electron/WebView2), hỗ trợ gõ tiếng Việt chuẩn (UniKey/EVKey), luôn nổi trên các ứng dụng khác và tích hợp giao diện **Floating Split View & Customization Studio** phong cách tối giản hiện đại.

## Tính năng chính (v0.5.0+)

- **Logo & Giao diện tối giản đồng bộ:** Icon squircle (nền trắng ngọc + thanh đầu vàng) đồng bộ từ `.exe`, bộ cài, khay hệ thống, bong bóng nổi đến cửa sổ Quản lý. Nhúng sẵn manifest `PerMonitorV2` DPI, `Common-Controls v6` và `asInvoker`.
- **Cửa sổ Quản lý co giãn linh hoạt (Floating Split View, Direct2D + DirectWrite):**
  - Hỗ trợ co giãn và phóng to toàn màn hình (`min 420×560`, mặc định `920×640` DIP) với **Floating Inset Sidebar** tự thu gọn khi cửa sổ hẹp và **lưới ghi chú 1–3 cột tự thích ứng** căn giữa gọn gàng.
  - Chế độ **Sáng / Tối / Theo Windows** tự động đồng bộ `AppsUseLightTheme` và màu thanh tiêu đề DWM Windows.
  - Phím tắt nhanh: `Ctrl+N` (Tạo mới), `Ctrl+F` (Tìm kiếm), `Ctrl+,` (Mở Tùy biến Studio), `↑/↓/←/→` (Điều hướng lưới 2D), `Enter` (Mở), `Delete` (Xóa ghi chú đang chọn), `Esc` (Xóa tìm kiếm / quay lại).
- **Trang Tùy biến Thực thụ (Customization Studio 2 cột):**
  - **Live Preview Studio** ghim bên phải phản hồi theo thời gian thực (phản ánh cỡ chữ, màu giấy, viền, kích thước và độ mờ — nhấn vào tờ ghi chú mẫu để đổi màu nhanh, kéo thanh dọc bên phải để chỉnh độ mờ).
  - **Giao diện & Phong cách:** 3 thẻ xem trước *Sáng / Tối / Hệ thống*, 5 bảng màu pastel, phong cách viền **Viền mềm (SoftMac)** hoặc **Cổ điển**, cỡ chữ ghi chú (**Nhỏ / Vừa / Lớn**), thanh trượt ngang **Độ trong suốt mặc định** (áp dụng cho ghi chú tạo mới), 3 preset kích thước (`Nhỏ / Vừa / Lớn`) + chỉnh tay `px`.
  - **Hành vi & Tự động ẩn:** Khởi động cùng Windows, luôn ghim trên cùng (đồng bộ tất cả ghi chú đang có), tự động ẩn thông minh (`5p / 15p / 30p / 60p` hoặc `1–1440p`; giữ trạng thái `auto_bubbled` bền vững qua JSON).
  - **Dữ liệu & Phím tắt:** Hiển thị đường dẫn `%LOCALAPPDATA%\RiNotes\` kèm nút **Mở thư mục**, nút **Khôi phục cài đặt mặc định**, bảng phím tắt và thẻ phiên bản.
- **Tờ ghi chú nổi, Bong bóng & Popover độ trong suốt:**
  - Bo góc `12 DIP`, viền mảnh đồng tông pastel (hoặc cổ điển), gợi ý `•••` tinh tế khi chưa hover và **Hover Pill Toolbar** gồm 4 nút: **Đổi màu nhanh · Độ trong suốt · Thu bong bóng · Ẩn (`×`)**.
  - **Menu chuột phải trong vùng soạn thảo:** Hoàn tác, Cắt, Sao chép, Dán, Chọn tất cả, danh sách kiểm (theo dòng logic không lỗi khi xuống dòng tự động), **Ghim luôn trên cùng**, đổi màu, độ trong suốt, thu bong bóng, ẩn.
  - **Popover chỉnh độ trong suốt dọc** kiểu Control Center (`46×176` DIP) đồng bộ Light/Dark, kéo mượt hoặc cuộn chuột (`WM_MOUSEWHEEL`).
  - **Bong bóng nổi `48×48` DIP** riêng cho từng ghi chú (cache raster tối ưu vẽ), khôi phục đúng trạng thái khi `Ẩn tất cả` / `Hiện tất cả`, kèm tự động ẩn/hiện thông minh sau 1.5 giây khi hết bị che.
- **Thông báo & Lưu trữ cục bộ chống hỏng file:**
  - Banner **Toast** đồng bộ Light/Dark trong cửa sổ Quản lý và **Desktop Toast** không cướp focus khi cửa sổ Quản lý đang ẩn (đối với cảnh báo/lỗi).
  - Lưu gọn bằng JSON **văn bản thuần (không mã hóa)** tại `%LOCALAPPDATA%\RiNotes\` (`notes.json`, `settings.json`), ghi nguyên tử có retry khi file bị khóa tạm thời, tự sao lưu `.bak.<timestamp>` nếu file lỗi, và tự khôi phục biểu tượng khay hệ thống khi `explorer.exe` khởi động lại. **Không lưu mật khẩu, OTP hoặc thông tin nhạy cảm vào ghi chú.**

## Tải về & Sử dụng

1. Tải **`RiNotes-Setup.exe`** mới nhất tại mục **[Releases](https://github.com/zinnphahoai-debug/RiNotes/releases)** (cài không cần quyền Admin).
2. Chạy `RiNotes-Setup.exe` — bộ cài tự động:
   - Cài đặt vào `%LOCALAPPDATA%\Programs\RiNotes\rinotes.exe`
   - Tạo **biểu tượng ngoài Desktop** và trong **Start Menu / Windows Search**
   - Đăng ký vào **Installed Apps** (gỡ cài đặt chuẩn Windows)
   - Bật tự động khởi động cùng Windows *(có thể tắt trong Cài đặt sau khi mở app)*
3. *(Tuỳ chọn)* Vẫn có thể tải lẻ `rinotes.exe` nếu muốn chạy trực tiếp không cài đặt.

### Kiểm chứng SHA-256 & lưu ý Windows SmartScreen

- Bản phát hành hiện tại (`v0.6.1`) **chưa được ký số Authenticode**, nên Windows SmartScreen có thể hiển thị cảnh báo *"Windows protected your PC"*. Bạn chỉ nên tải từ trang GitHub Releases chính thức và có thể tự đối chiếu mã băm SHA-256 với tệp **`SHA256SUMS.txt`** (hoặc trường `digest`) đính kèm trên trang Release trước khi chạy:
  ```powershell
  Get-FileHash .\RiNotes-Setup.exe -Algorithm SHA256
  ```
  - Lưu ý: Khi hoạt động, ứng dụng mặc định tự kiểm tra phiên bản mới qua HTTPS tới GitHub Releases API (3 giây sau khi mở và mỗi 6 giờ). Bạn có thể tắt trong **Cài đặt → Tự động kiểm tra cập nhật**. Không có nội dung ghi chú hay dữ liệu người dùng nào được gửi đi — xem [`PRIVACY.md`](PRIVACY.md).

## Kiến trúc mã nguồn

```text
RiNotes/
├── tools/package.ps1   # Build rinotes.exe + đóng gói bộ cài 1 file RiNotes-Setup.exe
└── crates/
    ├── core/           # Logic thuần Rust (KHÔNG phụ thuộc Windows): model, settings, store, geometry, autohide, debounce
    ├── platform/       # Dịch vụ Win32: lưu file nguyên tử, appearance registry, single-instance, màn hình/cửa sổ, startup, khay hệ thống
    ├── ui/             # Giao diện Win32: tờ note nổi có ghim (GDI + RichEdit), opacity popover & Quản lý/Studio (Direct2D + DirectWrite)
    ├── app/            # File thực thi mỏng + build.rs nhúng icon & VERSIONINFO
    ├── setup/          # Bộ cài đặt/gỡ cài đặt 1 file thuần Rust (Desktop/Start Menu shortcut, Uninstall registry)
    └── winres/         # Tiện ích build dùng chung tạo tài nguyên Win32 .res (icon + VS_VERSIONINFO)
```

## Tự biên dịch & đóng gói từ mã nguồn

Yêu cầu: Windows 10/11 (x86_64) và Rust toolchain MSVC (`rustc 1.100+`, edition 2024).

```powershell
# Chạy toàn bộ unit test
cargo test --workspace

# Kiểm tra clippy (cấm mọi khối unsafe chưa giải thích SAFETY)
cargo clippy --workspace --all-targets -- -D warnings

# Build bản Release + đóng gói bộ cài RiNotes-Setup.exe
powershell -ExecutionPolicy Bypass -File tools/package.ps1
```

File chạy được xuất tại `target\release\rinotes.exe` và bộ cài tại `target\release\RiNotes-Setup.exe`.

## Quyền riêng tư, Bảo mật & Giấy phép

- **Giấy phép:** Phân phối theo giấy phép **[MIT](LICENSE)** — Copyright (c) 2027 `zinnphahoai-debug`.
- **Thư viện bên thứ ba:** Xem danh sách và giấy phép các crate tại [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
- **Quyền riêng tư:** Không thu thập dữ liệu ghi chú, không quảng cáo, không telemetry; có tùy chọn mã hóa cục bộ Windows DPAPI — xem [`PRIVACY.md`](PRIVACY.md).
- **Báo cáo lỗi bảo mật:** Xem hướng dẫn tại [`SECURITY.md`](SECURITY.md).
- **Chính sách ký số:** Xem [`CODE_SIGNING_POLICY.md`](CODE_SIGNING_POLICY.md) và [`docs/SIGNING_GUIDE.md`](docs/SIGNING_GUIDE.md).
- **Miễn trừ bảo hành (`AS IS`):** Phần mềm phi thương mại này được cung cấp *"nguyên trạng"* (*AS IS*), không kèm bất kỳ bảo đảm rõ ràng hay ngầm định nào. Tác giả không chịu trách nhiệm đối với bất kỳ tổn thất dữ liệu hoặc thiệt hại nào phát sinh từ việc sử dụng phần mềm — vui lòng tự sao lưu định kỳ thư mục `%LOCALAPPDATA%\RiNotes\`.
- **Thương hiệu độc lập:** `RiNotes` là dự án cá nhân độc lập, không có liên kết hay được tài trợ bởi Microsoft Corporation, Apple Inc. hoặc tác giả UniKey/EVKey.

