# RiNotes — Bàn giao phiên làm việc (`v0.4.0` → tiếp theo)

Cập nhật: **2026-12-30**

## 1. Trạng thái hiện tại
- **Repository:** `zinnphahoai-debug/RiNotes` (`/home/antigravity/RiNotes`)
- **Branch / Commit trước bàn giao:** `main` tại `fabbb24`
- **Tag & Release mới nhất:** `v0.4.0` — GitHub Actions `Build & Release Windows` (run `52771541025`, `windows-latest`, **3m1s**) đã **PASS**
  - Trang Release: https://github.com/zinnphahoai-debug/RiNotes/releases/tag/v0.4.0
  - `RiNotes-Setup.exe`: `1,115,136` bytes (~1.06 MiB)
  - `rinotes.exe`: `758,784` bytes (~741 KiB)
- **Kiểm định cục bộ & CI:**
  - `cargo test -p rinotes-core -p rinotes-winres`: **33/33 PASS** (30 core + 3 winres)
  - `cargo clippy --target x86_64-pc-windows-msvc -- -D warnings` (toàn workspace): **PASS (0 warning)**
  - GitHub Actions `windows-latest` (`cargo test --workspace`, `cargo clippy`, `tools/package.ps1`): **PASS**

## 2. Tóm tắt các mốc đã hoàn thành
- **`72b8224` (Dọn tồn đọng `v0.2.0` + Opacity slider dọc):**
  - Hoàn tất batch collapse bubble (`apply_collapse_to_bubble_batch`), hỗ trợ `RolledUp` cũ, flush an toàn khi `WM_QUERYENDSESSION`/`WM_ENDSESSION`, tách crate dùng chung `crates/winres`.
  - Thêm thanh dọc chỉnh độ trong suốt kiểu âm lượng điện thoại (`crates/ui/src/opacity_popup.rs`).
- **`0a79397` (`v0.3.0` CI/CD Release):**
  - Thêm `.github/workflows/release.yml` tự build/test/clippy/đóng gói trên `windows-latest` và tự phát hành GitHub Release khi đẩy tag `v*`.
- **`fabbb24` (`v0.4.0` Đại tu UX/UI macOS & Logo B):**
  - **Logo B (macOS Squircle):** Thay mới `crates/app/assets/rinotes.ico` (6 độ phân giải `16/24/32/48/64/256`, resize premultiplied khử viền), `crates/ui/assets/rinotes_logo_64.bgra` và icon fallback trong `crates/platform/src/tray.rs`.
  - **Core & Platform:** Thêm `AppearanceMode` (`System`/`Light`/`Dark`), `NoteBorderStyle` (`SoftMac`/`Classic`), `NOTE_SIZE_PRESETS` trong `crates/core/src/settings.rs`; thêm `NoteCollection::apply_opacity_to_all` trong `crates/core/src/store.rs`; thêm `crates/platform/src/appearance.rs` đọc `AppsUseLightTheme` từ registry Windows.
  - **Cửa sổ Quản lý & Studio (Direct2D + DirectWrite):** Viết lại `crates/ui/src/mgr_layout.rs`, `mgr_paint.rs`, `mgr_win.rs`:
    - Mở khóa co giãn & phóng to (`WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN`, mặc định `920×640 DIP`, tối thiểu `420×560 DIP`).
    - Floating Inset Sidebar tự thu gọn khi hẹp, lưới ghi chú **1–3 cột** tự thích ứng, đồng bộ Light/Dark/System + DWM titlebar + `WM_SETTINGCHANGE`.
    - Trang Tùy biến Studio 2 cột gồm 3 mục (*Giao diện & Phong cách*, *Hành vi & Tự động ẩn*, *Dữ liệu & Phím tắt*) + **Live Preview Studio** ghim bên phải.
    - Phím tắt: `Ctrl+N`, `Ctrl+F`, `Ctrl+,`, mũi tên, `Enter`, `Esc`.
  - **Tờ ghi chú nổi, Bong bóng & Popover:** Cập nhật `crates/ui/src/theme.rs` (bo góc `12 DIP`, viền `SoftMac`/`Classic`, Hover Pill Toolbar 4 nút có `ColorButton`), `note_win.rs` (`set_border_style`, `CycleTheme`), `opacity_popup.rs` (`46×176 DIP` kiểu Control Center), `controller.rs` (`cycle_note_theme`, `ApplyOpacityToAllNotes`, `OpenDataFolder`).
  - Bump workspace lên `0.4.0` (`Cargo.toml`, `Cargo.lock`) và cập nhật `README.md`.

## 3. Trọng tâm phiên tiếp theo (theo phản hồi người dùng)
Người dùng phản hồi sau khi xem bản `v0.4.0`:
> **"Phần cài đặt với thông báo chưa được tốt lắm"**

Gợi ý việc cần làm đầu tiên khi mở phiên sau (hỏi rõ chi tiết hoặc xin ảnh chụp màn hình Windows trước khi code):
1. **Cải thiện phần Cài đặt / Studio** (`crates/ui/src/mgr_layout.rs`, `mgr_paint.rs`, `mgr_win.rs`):
   - Rà soát lại bố cục, khoảng cách, mật độ thông tin, hành vi cuộn, độ rõ ràng của các điều khiển (thanh trượt độ trong suốt dọc, stepper, segmented control, Appearance Thumbnails, Live Preview Studio khi cửa sổ hẹp/rộng).
   - Kiểm tra trải nghiệm hiển thị thực tế trên Windows DPI `100% / 125% / 150%`.
2. **Cải thiện hệ thống Thông báo** (`crates/ui/src/controller.rs`, `mgr_win.rs`, `crates/app/src/main.rs`):
   - Hiện tại app chủ yếu dùng `MessageBoxW` gốc của Windows cho cảnh báo/lỗi/xác nhận xóa và một badge nhỏ `✓ Đã lưu` (2 giây) trên toolbar khi lưu cài đặt.
   - Thiết kế lại hệ thống **toast / banner thông báo in-app** đồng bộ Light/Dark (ví dụ phản hồi khi *Áp dụng độ mờ cho tất cả ghi chú*, lỗi ghi file, xóa/khôi phục ghi chú, trạng thái lưu cài đặt), và cân nhắc hộp thoại xác nhận hoặc undo ngắn hạn nếu người dùng cần.

## 4. Kiến trúc mã nguồn chính
```text
RiNotes/
├── .github/workflows/release.yml   # CI Windows: test, clippy, package.ps1, release khi push tag v*
├── tools/package.ps1               # Build rinotes.exe + đóng gói RiNotes-Setup.exe
├── docs/SESSION_HANDOFF.md         # File bàn giao này
└── crates/
    ├── core/                       # Thuần Rust: model, settings, store, geometry, autohide, debounce
    ├── platform/                   # Win32: storage (AppData atomic), appearance (registry), monitors, instance, startup, tray, raii
    ├── ui/                         # Win32 UI: mgr_layout, mgr_paint, mgr_win, note_win, opacity_popup, theme, controller
    ├── app/                        # Entrypoint mỏng + assets/rinotes.ico + build.rs
    ├── setup/                      # Bộ cài/gỡ 1 file thuần Rust (không cần Admin)
    └── winres/                     # Build helper tạo file .res dùng chung (icon + VERSIONINFO)
```

## 5. Lưu ý kỹ thuật bắt buộc
- **`undocumented_unsafe_blocks = "deny"`:** Mọi khối `unsafe` đều phải có comment `// SAFETY:` riêng ngay phía trên.
- **Quy trình build & release:**
  - Trên VM Linux chỉ chạy được `cargo test -p rinotes-core -p rinotes-winres` và cross-Clippy:
    ```bash
    cargo clippy --workspace --exclude rinotes-setup --all-targets --target x86_64-pc-windows-msvc -- -D warnings
    RINOTES_EXE=/home/antigravity/RiNotes/target/release/rinotes.exe cargo clippy -p rinotes-setup --all-targets --target x86_64-pc-windows-msvc -- -D warnings
    ```
  - **Không** upload binary bằng `gh release create` từ VM Linux; luôn bump version, push `main` + đẩy tag `v*` để GitHub Actions `windows-latest` tự test và phát hành Release.
- **Thao tác sửa file:** Không gọi nhiều `replace_file_content` song song trên cùng 1 file (tránh corrupt UTF-8 / mất edit); sửa tuần tự hoặc dùng `write_to_file` khi viết lại file lớn.
- **Tương thích dữ liệu:** Giữ nguyên JSON tương thích ngược tại `%LOCALAPPDATA%\RiNotes\`, không yêu cầu quyền Admin/UAC.
- **Giao tiếp:** Trả lời ngắn gọn bằng **tiếng Việt**.

## 6. Đợt nâng cấp sau rà soát User Flow (`v0.5.0` → sẵn sàng `v0.6.0`)
- Đã hoàn tất toàn bộ hạng mục P0/P1/P2 từ kế hoạch rà soát `implementation_plan.md` (không thêm tính năng mới F1–F7):
  - **Core & Winres:** `RT_MANIFEST` (`PerMonitorV2`, `Common-Controls v6`, `asInvoker`), `was_bubble` / `auto_bubbled` bền vững trong JSON, `default_for_install_mode`, `cascade_offset_or_wrap`, `set_always_on_top` / `apply_always_on_top_to_all`, sắp xếp tìm kiếm mới nhất trước, `DEFAULT_TITLE = "Ghi chú chưa đặt tên"`, sửa toggle checklist theo dòng logic (UTF-16 an toàn cho tiếng Việt & emoji).
  - **Platform:** Retry `MoveFileExW` cho mã `ERROR_ACCESS_DENIED`/`ERROR_SHARING_VIOLATION`, `GRACEFUL_QUIT_MSG_ID` + `TaskbarCreated` (`TrayIcon::re_add`), `is_running_from_installed_dir`, `dpi_for_point`/`dpi_for_rect`.
  - **UI:** `desktop_toast.rs` không cướp focus khi Manager ẩn, cache raster bong bóng & `eye_geom`, hint `•••` khi chưa hover, đồng bộ Light/Dark + debounce 250ms cho `opacity_popup`, menu chuột phải RichEdit (Undo/Cut/Copy/Paste/Select All) + `Ghim luôn trên cùng`, Studio thanh trượt ngang + Live Preview tương tác (cỡ chữ, click đổi màu, kéo độ mờ), làm mờ điều khiển auto-hide khi tắt, nút **Khôi phục cài đặt mặc định**, single-click mở thẻ rỗng, điều hướng lưới 2D + scroll-into-view + phím `Delete`, on-demand timers (`SAVE_TIMER_ID` / `AUTO_HIDE_TIMER_ID` / `AUTO_REVEAL_TIMER_ID`), khôi phục `show_all` đúng kích thước bubble/rolled-up.
  - **Setup & CI:** `SetProcessDpiAwarenessContext`, gửi `RiNotesGracefulQuit` (đợi 2s) trước khi `TerminateProcess`, đọc `launch_on_startup` từ `settings.json`, thêm `QuietUninstallString`, cập nhật `tools/package.ps1` và trigger `push`/`pull_request` trên `main` trong `.github/workflows/release.yml`.
- **Lưu ý kiểm thử:** VM Linux chỉ có target `x86_64-unknown-linux-gnu` nên chỉ xác minh được `cargo test -p rinotes-core -p rinotes-winres`; biên dịch/clippy/test Windows (`platform`, `ui`, `app`, `setup`) sẽ được xác minh trên GitHub Actions (`windows-latest`).

