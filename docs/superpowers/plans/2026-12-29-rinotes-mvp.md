# Kế hoạch Triển khai RiNotes — Giai đoạn 1 (MVP)

> **Hướng dẫn thực thi:** Dùng `superpowers:executing-plans` (triển khai trực tiếp) hoặc `superpowers:subagent-driven-development` (chia subagent từng bước) để thực hiện lần lượt từng tác vụ bên dưới.

**Mục tiêu:** Xây dựng bản MVP Giai đoạn 1 của **RiNotes** — ứng dụng ghi chú nổi thuần Windows bằng Rust, nơi mỗi ghi chú hiển thị tối giản như một tờ giấy note màu pastel có ghim luôn nổi trên các ứng dụng khác, hỗ trợ cuộn gọn tại chỗ & ẩn hẳn, kèm cửa sổ Quản lý & Cài đặt tách biệt.

**Kiến trúc:** Workspace Rust gồm 4 crate (`rinotes-core`, `rinotes-platform`, `rinotes-ui`, `rinotes-app`) đặt trong `k:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes\`. Logic thuần (dữ liệu, cài đặt, tìm kiếm, nắn tọa độ màn hình, trì hoãn lưu) nằm hoàn toàn trong `rinotes-core` không phụ thuộc Windows; dịch vụ hệ điều hành (lưu file an toàn, chống mở trùng, danh sách màn hình, khay hệ thống) nằm ở `rinotes-platform`; cửa sổ ghi chú nổi (`RICHEDIT50W`), bộ vẽ tờ giấy có ghim và cửa sổ Quản lý/Cài đặt nằm ở `rinotes-ui`; `rinotes-app` là điểm khởi chạy mỏng.

**Công nghệ chính:** Rust 1.101+ (MSVC), crate `windows` (khai báo tập trung 1 lần ở workspace root), `serde` + `serde_json`, Windows `Msftedit.dll` (`RICHEDIT50W`), Win32 GDI + `WS_EX_LAYERED` (`LWA_COLORKEY | LWA_ALPHA`), `Shell_NotifyIconW`.

**Tài liệu thiết kế:** [2026-12-29-rinotes-design.md](file:///k:/CaNhan/02_DuAn/T%E1%BB%91i%20%C6%B0u%20Winddows/RiNotes/docs/superpowers/specs/2026-12-29-rinotes-design.md)

## Ràng buộc toàn cục

- Thư mục gốc dự án là `k:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes\`; mã nguồn, tài liệu và dữ liệu mặc định (`data/notes.json`, `data/settings.json`) nằm gọn trong thư mục này (tự động chuyển sang `%LOCALAPPDATA%\RiNotes\` nếu thư mục chạy chỉ đọc).
- `crates/core` **tuyệt đối không** phụ thuộc vào `windows` hay `windows-sys`.
- Toàn bộ feature của crate `windows` khai báo **một lần duy nhất** tại `[workspace.dependencies]` ở `Cargo.toml` gốc và kế thừa bằng `windows.workspace = true`.
- Bật `[workspace.lints.clippy] undocumented_unsafe_blocks = "deny"` cho mọi crate; mọi khối `unsafe` đều phải có chú thích `// SAFETY:`; toàn bộ tài nguyên Win32 bọc bằng RAII `Drop`.
- Chỉ chạy ở quyền người dùng thông thường (không yêu cầu Administrator).
- Bật `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` để hiển thị sắc nét trên mọi màn hình.
- Cấu hình release: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, và `[profile.dev.package."*"] debug = false`.
- Khung ghi chú nổi dùng `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED` và nhúng `RICHEDIT50W` ở chế độ `TM_PLAINTEXT` để gõ tiếng Việt (UniKey/EVKey) chuẩn xác.
- Bấm `×` trên khung ghi chú chỉ **Ẩn** (không xóa); bấm `×` trên cửa sổ Quản lý chỉ thu gọn về khay hệ thống.

## 5 tình huống rủi ro trọng tâm cần khóa bằng test

1. **Cắt tiêu đề tiếng Việt UTF-8 nhiều byte:** `derive_title` không bao giờ được cắt giữa chừng ký tự có dấu (gây panic trong Rust) và phải trả về `"Untitled Note"` khi nội dung rỗng hoặc toàn khoảng trắng (kiểm thử ở Tác vụ 2).
2. **Tháo màn hình phụ & tọa độ âm:** Ghi chú lưu ở màn hình phụ bên trái (`x < 0`) phải giữ nguyên khi màn hình đó còn cắm, và tự nắn gọn vào màn hình gần nhất đang hoạt động khi màn hình phụ bị tháo (kiểm thử ở Tác vụ 2).
3. **File `notes.json` bị hỏng hoặc ghi dở khi khởi động:** JSON lỗi không được làm sập ứng dụng hay bị ghi đè mất dấu vết — phải sao lưu ra `notes.json.bak.<timestamp>` và trả về trạng thái phục hồi an toàn (kiểm thử ở Tác vụ 3).
4. **Giữ nguyên trạng thái cuộn gọn sau khi *Ẩn tất cả* -> *Hiện tất cả*:** Ghi chú đang `RolledUp` trước khi ẩn phải khôi phục lại đúng trạng thái `RolledUp` kèm chiều cao gốc `rect.height`; trong khi bấm mở từ cửa sổ Quản lý sẽ tự mở rộng để gõ ngay (kiểm thử ở Tác vụ 2).
5. **Gõ nhanh rồi ẩn/thoát ngay lập tức (chưa kịp hết 400 ms debounce):** Thay đổi đang chờ lưu phải được ghi ngay xuống đĩa khi mất focus, ẩn ghi chú hoặc thoát ứng dụng để không mất bất kỳ ký tự nào (kiểm thử ở Tác vụ 2 & Tác vụ 5).

---

## Cấu trúc tệp dự kiến

- `RiNotes/.gitignore` — Bỏ qua `target/` và `data/`.
- `RiNotes/Cargo.toml` — Khai báo workspace, thư viện dùng chung (`windows`, `serde`, `serde_json`), lints và profile build.
- `RiNotes/crates/core/Cargo.toml` — Crate lõi thuần Rust (`rinotes-core`), chỉ dùng `serde` & `serde_json`.
- `RiNotes/crates/core/src/lib.rs` — Xuất các module công khai.
- `RiNotes/crates/core/src/model.rs` — `Note`, `NoteRect`, `NoteStyle`, `NoteKind`, `Visibility`, `NotesFile` (`schema_version: 1`) kèm `#[serde(default)]` chừa sẵn cho Giai đoạn 2.
- `RiNotes/crates/core/src/settings.rs` — `AppSettings` (`schema_version: 1`), hàm kiểm tra & giới hạn giá trị hợp lệ.
- `RiNotes/crates/core/src/store.rs` — `NoteCollection` (thêm/sửa/xóa, `derive_title`, tìm kiếm không phân biệt hoa thường, `toggle_roll_up`/`hide_note`/`show_note_from_manager`/`hide_all`/`show_all`).
- `RiNotes/crates/core/src/geometry.rs` — `MonitorRect`, `clamp_rect_to_monitors`, `default_starter_rect`, `cascade_new_note_rect`, `ROLLED_UP_HEIGHT_DIP`.
- `RiNotes/crates/core/src/debounce.rs` — `SaveDebouncer` quản lý trạng thái trì hoãn lưu (`mark_dirty`, `poll_due`, `flush_now`).
- `RiNotes/crates/platform/Cargo.toml` — Crate dịch vụ Windows (`rinotes-platform`).
- `RiNotes/crates/platform/src/raii.rs` — Các wrapper RAII (`OwnedHandle`, `OwnedHIcon`, `OwnedHMenu`, `OwnedHBrush`, `OwnedHPen`, `OwnedHFont`).
- `RiNotes/crates/platform/src/storage.rs` — Chọn thư mục lưu portable/AppData, ghi file nguyên tử (`.tmp` + `sync_all` + `MoveFileExW`), đọc file kèm sao lưu `.bak.<ts>` nếu hỏng.
- `RiNotes/crates/platform/src/monitors.rs` — `enumerate_monitor_work_areas() -> Vec<MonitorRect>`.
- `RiNotes/crates/platform/src/instance.rs` — `SingleInstanceGuard` (`Local\RiNotesSingleInstance` mutex + gửi thông điệp đánh thức).
- `RiNotes/crates/platform/src/tray.rs` — `TrayIcon` (`Shell_NotifyIconW`) + menu chuột phải.
- `RiNotes/crates/ui/Cargo.toml` — Crate giao diện Win32 (`rinotes-ui`).
- `RiNotes/crates/ui/src/theme.rs` — Bảng màu pastel (`#FFF6CC`, `#3A3A3A`, màu khóa trong suốt `#FF00FF`), hàm quy đổi DPI, tính bố cục (`NoteLayoutMetrics`, `hit_test_note`), bộ vẽ GDI tờ giấy bo góc + góc gấp + chiếc ghim + nút mờ khi di chuột.
- `RiNotes/crates/ui/src/note_win.rs` — Cửa sổ `NoteWindow` (`WS_POPUP | WS_CLIPCHILDREN`, `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED`), kéo di chuyển/đổi kích thước, bấm đúp cuộn gọn, nút ẩn/cuộn gọn khi di chuột, menu chuột phải, nhúng `RICHEDIT50W`.
- `RiNotes/crates/ui/src/mgr_win.rs` — Cửa sổ `ManagerWindow` tách biệt: ô tìm kiếm, danh sách ghi chú kèm trạng thái, nút *Tạo mới*, bấm để mở/tập trung, nút *Xóa* có xác nhận `MessageBoxW`, và khu vực Cài đặt riêng.
- `RiNotes/crates/ui/src/controller.rs` — `AppController` kết nối `NoteCollection`, `AppSettings`, `DataStore`, `TrayIcon`, các `NoteWindow`, `ManagerWindow`, bộ đếm `WM_TIMER` lưu tự động, sự kiện đổi màn hình `WM_DISPLAYCHANGE` và tín hiệu mở trùng.
- `RiNotes/crates/app/Cargo.toml` — Crate file chạy mỏng (`rinotes-app`, tạo ra `rinotes.exe`).
- `RiNotes/crates/app/src/main.rs` — `#![windows_subsystem = "windows"]`, bật DPI V2, kiểm tra single-instance, nạp dữ liệu & cài đặt, tạo ghi chú mẫu lần đầu, chạy vòng lặp thông điệp, ghi nốt dữ liệu trước khi thoát.

---

### Tác vụ 1: Khởi tạo Workspace, Mô hình dữ liệu & Cài đặt (`rinotes-core`)

**Tệp tạo mới:**
- `RiNotes/.gitignore`
- `RiNotes/Cargo.toml`
- `RiNotes/crates/core/Cargo.toml`
- `RiNotes/crates/core/src/lib.rs`
- `RiNotes/crates/core/src/model.rs`
- `RiNotes/crates/core/src/settings.rs`

**Giao diện cung cấp:**
- `rinotes_core::model::{Note, NoteId, NoteRect, NoteStyle, NoteKind, ChecklistItem, Visibility, NotesFile, SCHEMA_VERSION}`
- `rinotes_core::settings::{AppSettings, MIN_NOTE_WIDTH, MIN_NOTE_HEIGHT, MAX_NOTE_WIDTH, MAX_NOTE_HEIGHT, DEFAULT_NOTE_WIDTH, DEFAULT_NOTE_HEIGHT}`
- `AppSettings::validated(self) -> AppSettings`

- [ ] **Bước 1: Tạo khung workspace và cấu hình `crates/core`**
  Tạo `.gitignore`, `Cargo.toml` gốc (với `resolver = "3"`, `windows` khai báo 1 lần ở `[workspace.dependencies]`, lint `undocumented_unsafe_blocks = "deny"`, profile dev/release tối ưu), và `crates/core/Cargo.toml` chỉ phụ thuộc `serde` và `serde_json`.

- [ ] **Bước 2: Viết unit test kiểm tra dữ liệu và cài đặt trước (TDD)**
  - `notes_file_roundtrip_and_forward_compatible_defaults`: kiểm tra đọc JSON tối giản thiếu các trường Giai đoạn 2 (`style`, `kind`, `checklist`, `always_on_top`, `was_rolled_up`) vẫn tự điền đúng mặc định (`classic_pin`, `push_pin`, `pastel_yellow`, `opacity = 255`, `always_on_top = true`) và ghi/đọc vòng tròn khớp 100%.
  - `settings_clamps_out_of_range_dimensions_and_defaults_missing_fields`: kiểm tra kích thước quá nhỏ/quá lớn tự nắn về khoảng `200..=1200` × `150..=1000` và `opacity >= 60`.

- [ ] **Bước 3: Chạy `cargo test -p rinotes-core --lib` xác nhận test chưa đạt (đỏ)**

- [ ] **Bước 4: Cài đặt `model.rs`, `settings.rs` và xuất qua `lib.rs`**

- [ ] **Bước 5: Chạy lại `cargo test -p rinotes-core --lib` xác nhận toàn bộ test đạt (xanh)**

---

### Tác vụ 2: Bộ quản lý ghi chú, Nắn tọa độ đa màn hình & Trì hoãn lưu (`rinotes-core`)

**Tệp tạo/sửa:**
- Tạo: `RiNotes/crates/core/src/store.rs`, `geometry.rs`, `debounce.rs`
- Sửa: `RiNotes/crates/core/src/lib.rs`

**Giao diện cung cấp:**
- `NoteCollection`: `from_file`, `to_file`, `create_note`, `update_content`, `update_rect`, `toggle_roll_up`, `hide_note`, `show_note_from_manager`, `hide_all`, `show_all`, `delete_note`, `search`, `get`, `all`, `derive_title(content: &str, max_chars: usize) -> String`
- `geometry`: `MonitorRect`, `ROLLED_UP_HEIGHT_DIP`, `clamp_rect_to_monitors`, `default_starter_rect`, `cascade_new_note_rect`
- `SaveDebouncer`: `new(delay_ms)`, `mark_dirty(now_ms)`, `poll_due(now_ms) -> bool`, `flush_now() -> bool`, `is_dirty() -> bool`

- [ ] **Bước 1: Viết unit test bao phủ các tình huống trọng tâm (#1, #2, #4, #5)**
  - `derive_title_handles_vietnamese_utf8_truncation_and_blank_notes` (tiếng Việt có dấu cắt đúng biên ký tự `char`, chuỗi rỗng trả `"Untitled Note"`).
  - `hide_all_then_show_all_preserves_rolled_up_state_and_expanded_height`.
  - `show_note_from_manager_expands_rolled_up_and_hidden_notes`.
  - `search_matches_vietnamese_case_insensitively`.
  - `clamp_rect_preserves_negative_left_monitor_and_recovers_disconnected_monitor`.
  - `debouncer_waits_for_delay_and_flushes_immediately_on_exit`.

- [ ] **Bước 2: Chạy `cargo test -p rinotes-core --lib` xác nhận test chưa đạt**

- [ ] **Bước 3: Cài đặt `store.rs`, `geometry.rs`, `debounce.rs`**

- [ ] **Bước 4: Chạy `cargo test -p rinotes-core --lib` xác nhận toàn bộ test vượt qua trong <2 giây**

---

### Tác vụ 3: Dịch vụ Hệ điều hành Windows (`rinotes-platform`)

**Tệp tạo/sửa:**
- Sửa: `RiNotes/Cargo.toml` (thêm `"crates/platform"`)
- Tạo: `RiNotes/crates/platform/Cargo.toml`, `src/lib.rs`, `raii.rs`, `storage.rs`, `monitors.rs`, `instance.rs`, `tray.rs`

**Giao diện cung cấp:**
- `raii`: `OwnedHandle`, `OwnedHIcon`, `OwnedHMenu`, `OwnedHBrush`, `OwnedHPen`, `OwnedHFont`
- `DataStore`: `resolve_default`, `with_dir`, `load_notes -> LoadOutcome<NotesFile>`, `save_notes`, `load_settings`, `save_settings`
- `enumerate_monitor_work_areas() -> Vec<MonitorRect>`
- `SingleInstanceGuard`: `acquire`, `broadcast_wakeup`, `wakeup_message_id`
- `TrayIcon`: `new`, `show_context_menu -> Option<TrayMenuCommand>` (`NewNote`, `OpenManager`, `ShowAll`, `HideAll`, `Exit`)

- [ ] **Bước 1: Viết test cho lưu trữ nguyên tử, sao lưu file lỗi (#3) và chống mở trùng**
  - `atomic_save_and_load_notes_roundtrip` (không để sót file `.tmp`).
  - `corrupt_notes_json_creates_backup_and_returns_recovered_outcome` (JSON bị cắt ngang -> tạo `notes.json.bak.<ts>` giữ nguyên dữ liệu gốc và trả `LoadOutcome::RecoveredCorrupt`).
  - `single_instance_guard_blocks_second_acquire_until_dropped` (dùng tên mutex test riêng theo PID).

- [ ] **Bước 2: Chạy `cargo test -p rinotes-platform --lib` xác nhận test chưa đạt**

- [ ] **Bước 3: Cài đặt `raii.rs`, `storage.rs` (dùng `MoveFileExW` + `sync_all`), `monitors.rs`, `instance.rs`, `tray.rs` (tự tạo icon giấy note pastel nhúng sẵn không cần file `.ico` ngoài)**

- [ ] **Bước 4: Chạy `cargo test -p rinotes-platform --lib` và `cargo clippy -p rinotes-platform --all-targets -- -D warnings` xác nhận đạt 0 cảnh báo**

---

### Tác vụ 4: Cửa sổ Ghi chú Nổi có Ghim & Bộ vẽ Giấy Pastel (`rinotes-ui`)

**Tệp tạo/sửa:**
- Sửa: `RiNotes/Cargo.toml` (thêm `"crates/ui"`)
- Tạo: `RiNotes/crates/ui/Cargo.toml`, `src/lib.rs`, `src/theme.rs`, `src/note_win.rs`

**Giao diện cung cấp:**
- `theme`: `NoteLayoutMetrics`, `HitZone`, `COLORKEY_TRANSPARENT`, `scale_dip`, `compute_note_layout`, `hit_test_note`, `paint_pinned_note`
- `NoteWindow`: `create`, `show_and_focus`, `hide`, `set_rect`, `set_visibility`, `set_always_on_top`, `current_content`, `hwnd`
- `NoteUiEvent`: `ContentChanged`, `RectChanged`, `FocusLost`, `ToggleRollUp`, `HideRequested`, `NewNoteFrom`, `OpenManager`

- [ ] **Bước 1: Viết unit test thuần cho bố cục & vùng bấm (hit-test) ở 100% và 150% DPI trong `theme.rs`**
  Kiểm tra chiếc ghim nhô lên đúng phía trên tờ giấy, vùng `RichEdit` nằm gọn trong lòng giấy không đè viền/góc gấp, khi cuộn gọn thì ẩn vùng soạn thảo và khóa kéo chiều dọc, bấm vào ghim/mép trên trả về vùng kéo di chuyển (`HitZone::Drag`), bấm vào nút góc phải trả về `RollUpButton`/`HideButton`.

- [ ] **Bước 2: Chạy `cargo test -p rinotes-ui --lib` xác nhận test chưa đạt**

- [ ] **Bước 3: Cài đặt `theme.rs` và `note_win.rs`**
  - `theme.rs`: Vẽ nền khóa trong suốt `#FF00FF`, tờ giấy bo góc màu vàng kem pastel `#FFF6CC` viền than `#3A3A3A` (~2px) + góc gấp nhỏ, chiếc ghim bấm nhô lên giữa mép trên, dòng tiêu đề khi cuộn gọn và 2 nút mờ nhỏ `▾`/`×` chỉ hiện khi di chuột lên mép trên.
  - `note_win.rs`: Nạp `Msftedit.dll`, tạo cửa sổ `WS_POPUP | WS_CLIPCHILDREN` + `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED` (`LWA_COLORKEY | LWA_ALPHA`), nhúng `RICHEDIT50W` nền `#FFF6CC` chế độ `TM_PLAINTEXT`, xử lý `WM_NCHITTEST`, bấm đúp cuộn gọn, menu chuột phải nhanh, `EN_CHANGE`, `WM_ACTIVATE(WA_INACTIVE)`, `WM_EXITSIZEMOVE`, `WM_DPICHANGED`.

- [ ] **Bước 4: Chạy `cargo test -p rinotes-ui --lib` và `cargo clippy -p rinotes-ui --all-targets -- -D warnings` xác nhận đạt 0 cảnh báo**

---

### Tác vụ 5: Cửa sổ Quản lý & Cài đặt Tách biệt, Bộ điều phối & File chạy (`rinotes-ui` + `rinotes-app`)

**Tệp tạo/sửa:**
- Sửa: `RiNotes/Cargo.toml` (thêm `"crates/app"`), `RiNotes/crates/ui/src/lib.rs`
- Tạo: `RiNotes/crates/ui/src/mgr_win.rs`, `RiNotes/crates/ui/src/controller.rs`, `RiNotes/crates/app/Cargo.toml`, `RiNotes/crates/app/src/main.rs`

**Giao diện cung cấp:**
- `ManagerWindow`: `create`, `show_and_focus`, `hide`, `is_visible`, `refresh_notes`, `sync_settings`
- `AppController`: `start(store, wakeup_msg)`, `run_message_loop`, `flush_pending_saves`
- File thực thi: `RiNotes/target/release/rinotes.exe`

- [ ] **Bước 1: Cài đặt `mgr_win.rs` (Cửa sổ Quản lý & Cài đặt RiNotes tách biệt)**
  - Khu vực Quản lý: ô tìm kiếm trực tiếp, nút *Tạo ghi chú mới*, danh sách ghi chú kèm nhãn trạng thái (`[Mở]`, `[Cuộn]`, `[Ẩn]`), bấm đúp hoặc nút *Mở* để bật/tập trung ghi chú, nút *Xóa* có hộp thoại xác nhận `MessageBoxW`.
  - Khu vực Cài đặt (bộ xử lý riêng): chỉnh chiều rộng/chiều cao mặc định, hộp kiểm *Mặc định luôn nổi trên cùng*, nút *Lưu cài đặt*, cùng dòng giới thiệu nhẹ các tiện ích mở rộng Giai đoạn 2.
  - Bấm `×` chỉ ẩn cửa sổ về khay hệ thống.

- [ ] **Bước 2: Cài đặt `controller.rs`**
  Tạo cửa sổ ẩn giữ biểu tượng khay hệ thống, xử lý `WM_TIMER` 100 ms gọi `SaveDebouncer`, lưu ngay khi mất focus / cuộn gọn / ẩn / xóa / thoát (Rủi ro #5), xử lý `WM_DISPLAYCHANGE` nắn lại tọa độ ghi chú khi đổi màn hình, và xử lý tín hiệu đánh thức khi mở trùng ứng dụng.

- [ ] **Bước 3: Cài đặt `crates/app/Cargo.toml` và `crates/app/src/main.rs`**
  `#![windows_subsystem = "windows"]`, bật Per-Monitor DPI V2, kiểm tra `SingleInstanceGuard`, mở `DataStore`, khởi chạy `AppController` và đảm bảo lưu toàn bộ dữ liệu trước khi kết thúc.

- [ ] **Bước 4: Kiểm định toàn bộ workspace**
  Chạy từ thư mục `RiNotes/`:
  1. `cargo test --workspace` — toàn bộ unit test đều đạt.
  2. `cargo clippy --workspace --all-targets -- -D warnings` — 0 cảnh báo, 0 lỗi (đảm bảo mọi khối `unsafe` đều có giải thích hợp lệ).
  3. `cargo build --release` — biên dịch thành công ra `RiNotes\target\release\rinotes.exe` gọn nhẹ.
