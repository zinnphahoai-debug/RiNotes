# RiNotes — Tóm tắt Phiên & Bàn giao Tiếp tục (Session Handoff)

**Cập nhật lần cuối:** 2026-12-30  
**Thư mục dự án:** `k:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes`  
**GitHub (Public):** `https://github.com/zinnphahoai-debug/RiNotes`  
**Nhánh hiện tại:** `main` (sạch, đang **đi trước `origin/main` 4 commit v0.2.0** trước khi lưu file này — chưa push v0.2.0 lên GitHub)

---

## 1. Trạng thái hiện tại (v0.2.0 đã cài trực tiếp trên máy)

### Đã hoàn thiện & xác minh
- **Kiến trúc Rust workspace 5 crate** (`edition = "2024"`, `resolver = "3"`, `windows = "0.101.0"` khai báo tập trung **1 lần** ở `Cargo.toml` gốc, `undocumented_unsafe_blocks = "deny"`, mọi khối `unsafe` đều có `// SAFETY:`):
  - `crates/core` — 100% Rust thuần (**0 dependency `windows`**): `model.rs`, `settings.rs`, `store.rs`, `geometry.rs`, `autohide.rs`, `debounce.rs`.
  - `crates/platform` — Dịch vụ Win32 + RAII: `raii.rs`, `storage.rs` (atomic JSON + sao lưu `.bak.<ts>` + tự di trú sang `%LOCALAPPDATA%\RiNotes`), `monitors.rs` (ưu tiên `MONITORINFOF_PRIMARY` + `enumerate_blocking_window_rects`), `instance.rs` (`Local\RiNotesSingleInstance`), `startup.rs` (`HKCU\...\Run\RiNotes`), `tray.rs` (Concept 04 icon).
  - `crates/ui` —
    - `theme.rs` & `note_win.rs`: Tờ note nổi pastel có ghim (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED` + `LWA_COLORKEY` `#FF00FF`, `RICHEDIT50W` `TM_PLAINTEXT` hỗ trợ gõ tiếng Việt UniKey/EVKey + `WS_VSCROLL`).
    - **Bong bóng nổi riêng cho từng ghi chú (`48×48` DIP):** Nền tròn theo đúng màu pastel của ghi chú + **logo Concept 04** căn giữa (không số đếm, không chữ cái, không gom chung `DockWindow`). Kéo thả tự do (nhớ tọa độ riêng, clamp theo kích thước bong bóng), bấm 1 cái bung lại, chuột phải mở menu nhanh.
    - **Tự ẩn & Tự hiện lại thông minh:** Hết thời gian chờ (`auto_hide_minutes`) khi có cửa sổ app khác che vùng note → tự thu thành bong bóng riêng (`auto_bubbled_ids`); thu nhỏ hết app / vùng note trống liên tục **1.5s** → tự bung lại (không cướp focus). Bong bóng bấm tay thu gọn sẽ giữ nguyên cho tới khi người dùng bấm vào.
    - `mgr_layout.rs`, `mgr_paint.rs`, `mgr_win.rs`: Cửa sổ Quản lý & Cài đặt **khóa cứng kích thước `400×640` DIP** (gỡ `WS_MAXIMIZEBOX | WS_THICKFRAME`, không phóng to toàn màn hình), giao diện **Windows Sticky Notes** bằng **Direct2D + DirectWrite (`vi-VN`)**, 1 nút mắt Ẩn/Hiện toàn cục (xét toàn bộ collection), mỗi thẻ có **chấm tròn đổi 5 màu pastel** + **nút Mắt Ẩn/Hiện đơn lẻ** ở góc dưới phải, menu `⋯` tối giản (không ghi chữ tên màu), trang Cài đặt cuộn mượt (Khởi động cùng Windows, Tự động ẩn, Mặc định).
    - `controller.rs`: Hàng đợi sự kiện `Dispatcher` (`VecDeque` + `DrainGuard`) chống panic `RefCell`, lưu ngay trên mọi sự kiện rời focus/ẩn/thoát.
  - `crates/app` — Binary `rinotes.exe` (`#![windows_subsystem = "windows"]`, DPI V2, `build.rs` nhúng icon Concept 04 6 độ phân giải + `RT_VERSION` `FileDescription = "RiNotes"`, `0.2.0.0`).
  - `crates/setup` — Bộ cài 1 file thuần Rust `RiNotes-Setup.exe` (không cần Admin/UAC, hỗ trợ `--silent` và `--uninstall`, tạo Desktop shortcut + Start Menu/Windows Search shortcut + `HKCU\...\Uninstall\RiNotes` + `HKCU\...\Run\RiNotes`, tự gỡ an toàn qua `System32\cmd.exe /D` + `System32\ping.exe`, chặn `%`/`!`, giải mã `HRESULT` `FACILITY_WIN32`).
- **Tài liệu & đóng gói:** `README.md`, `tools/package.ps1`, `docs/superpowers/specs/2026-12-29-rinotes-design.md`, `docs/superpowers/plans/2026-12-29-rinotes-mvp.md`.

### Kiểm định & Artifact hiện có
- **Unit test:** `cargo test --workspace` → **74/74 đạt** (`core`: 26, `platform`: 15, `setup`: 6, `ui`: 27).
- **Clippy:** `cargo clippy --workspace --all-targets -- -D warnings` → **0 cảnh báo, 0 lỗi**.
- **Build đóng gói (`tools/package.ps1`):**
  - `target\release\rinotes.exe` — **674,304 bytes** (`SHA256=A6778CDC5471CBD6ABEB73AC0E2BF0A98785F38330D9B85AA9D3B44AE77E2C41`)
  - `target\release\RiNotes-Setup.exe` — **1,097,216 bytes** (`SHA256=997AB63BEA037A1D08AFD196A08F5CD08334D8211F4F749698C31E06B1ECFFA1`)
- **Đã cài trên máy hiện tại (xác nhận tồn tại đủ):**
  - App: `%LOCALAPPDATA%\Programs\RiNotes\rinotes.exe` (+ `rinotes-uninstall.exe`)
  - Dữ liệu (JSON): `%LOCALAPPDATA%\RiNotes\notes.json` & `settings.json` (đã di trú từ `target\release\data\`)
  - Desktop shortcut: `C:\Users\ASUS\OneDrive\Máy tính\RiNotes.lnk`
  - Start Menu shortcut: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\RiNotes.lnk`
  - Registry: `HKCU\...\Uninstall\RiNotes` (`v0.2.0`) và `HKCU\...\Run\RiNotes`

### Trạng thái Git & GitHub
- **Release đang public trên GitHub:** mới chỉ có **`v0.1.0`** (`d21408c`, đính kèm `rinotes.exe` cũ `670,720` bytes).
- **4 commit v0.2.0 đã nằm trên `main` local nhưng CHƯA đẩy lên GitHub:**
  - `271bbec` `feat: lock Manager window size, embed VERSIONINFO, and standardize AppData storage`
  - `dea3c59` `feat(setup): add single-file Rust installer and packaging script`
  - `f0531a3` `fix(setup): harden deferred self-delete and unwrap FACILITY_WIN32 HRESULTs`
  - `aa6448a` `docs: update README for RiNotes-Setup.exe and AppData storage`

---

## 2. Quyết định thiết kế đã chốt (không tự đổi nếu user chưa yêu cầu)

- **Giữ JSON** (`notes.json`, `settings.json`) tại `%LOCALAPPDATA%\RiNotes\` — user xác nhận ~5 ghi chú là quá đủ, không cần SQLite.
- **Logo:** Concept 04 (sổ tay chữ R + bút chì nền vàng cam), nhúng qua `.ico` + `rinotes_logo_64.bgra`.
- **Bong bóng:** Làm **riêng** cho từng ghi chú, **không gom chung**, **không hiện số đếm**, chỉ nền pastel theo màu note + logo Concept 04 ở giữa.
- **Cửa sổ Quản lý:** Phong cách Windows Sticky Notes 1 cột, **khóa cứng kích thước `400×640` DIP** (không maximize, không resize).
- **Menu `⋯` trên thẻ:** Không ghi tên màu bằng chữ; đổi màu bằng chấm tròn góc dưới phải, Ẩn/Hiện bằng icon Mắt góc dưới phải.
- **Quyền chạy:** Luôn chạy quyền người dùng thường (standard user), không cần Admin/UAC.

---

## 3. Việc ưu tiên đề xuất cho phiên tiếp theo

1. **Đẩy `v0.2.0` lên GitHub** (khi user đồng ý):
   - `git push origin main`
   - Tạo Release **`v0.2.0`** đính kèm cả `target\release\RiNotes-Setup.exe` và `target\release\rinotes.exe`.
2. **Kiểm tra thực tế sau khi user dùng thử `v0.2.0`:**
   - Xác nhận icon Desktop, tìm `RiNotes` trong Windows Search, tên `RiNotes` trong Task Manager, độ mượt gõ tiếng Việt UniKey/EVKey, hành vi bong bóng riêng & tự hiện sau 1.5s.
   - Ghi nhận các chỉnh sửa nhỏ còn tồn đọng từ các lượt review (nếu user gặp khi dùng):
     - Batching trong `handle_timer_tick` khi nhiều note hết giờ cùng lúc (`controller.rs`).
     - Thêm `CMD_COLLAPSE_BUBBLE` cho thẻ `RolledUp` cũ trong `mgr_win.rs` (nếu còn).
     - Chặn `WM_QUERYENDSESSION`/`WM_ENDSESSION` để flush lưu khi tắt máy/đăng xuất Windows.
     - Trích xuất logic `.res`/`VS_VERSIONINFO` dùng chung giữa `crates/app/build.rs` và `crates/setup/build.rs`.
3. **Tính năng Giai đoạn 2 (khi user muốn phát triển tiếp — schema đã chừa sẵn trường `shape`, `pin_style`, `opacity`, `kind`, `checklist`):**
   - Nhiều hình dáng giấy note & kiểu ghim/băng dính (theo ảnh mẫu đầu tiên user gửi).
   - Thanh trượt chỉnh độ trong suốt (`WS_EX_LAYERED` + `LWA_ALPHA`).
   - Chế độ ghi chú Checklist tương tác.
   - Tự động cập nhật từ GitHub Releases (kèm kiểm tra SHA-256).

---

## 4. Lệnh nhanh để kiểm tra / build lại

```powershell
cd "k:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes"
git status -sb
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
powershell -ExecutionPolicy Bypass -File tools/package.ps1
```
