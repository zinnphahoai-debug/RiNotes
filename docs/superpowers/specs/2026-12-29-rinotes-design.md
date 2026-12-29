# RiNotes (Ứng dụng Ghi chú Nổi thuần Windows bằng Rust) — Tài liệu Thiết kế

**Ngày tạo:** 2026-12-29
**Trạng thái:** Đã được duyệt (cập nhật theo hình mẫu và tên RiNotes)
**Thư mục dự án:** `k:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes`
**Nền tảng mục tiêu:** Windows 10 / 11 (x86_64)
**Ngôn ngữ & Công nghệ:** Rust (1.101+), Win32 API qua crate `windows` + trình soạn thảo `RichEdit` gốc của Windows (`Msftedit.dll`)

---

## 1. Mục đích & Lý do xây dựng

Khi làm việc trên máy tính (duyệt web, viết tài liệu, lập trình, mở nhiều phần mềm), người dùng thường cần giữ sẵn các mẩu ghi chú ngắn hoặc việc cần nhớ ngay trước mắt mà không phải liên tục chuyển cửa sổ (Alt+Tab). Các ứng dụng ghi chú hiện có thường bị che khuất khi mở ứng dụng khác, tốn nhiều RAM (nếu chạy bằng Electron/WebView), hoặc có khung cửa sổ rườm rà gây rối mắt.

**RiNotes** là ứng dụng **ghi chú nổi thuần Windows viết bằng Rust**, siêu nhẹ và tối giản: mỗi ghi chú hiển thị trên màn hình chỉ đơn giản như một tờ giấy note màu pastel dễ thương có chiếc ghim gắn phía trên, mặc định luôn nổi trên các ứng dụng khác, tự do di chuyển và phóng to/thu nhỏ, đồng thời có thể cuộn gọn tại chỗ hoặc ẩn hẳn đi khi cần. Toàn bộ phần quản lý danh sách và cài đặt được tách riêng thành một cửa sổ ứng dụng với bộ xử lý độc lập.

---

## 2. Mục tiêu, Phạm vi & Điều cần tránh

### Mục tiêu (Giai đoạn 1 — Bản đơn giản, gọn nhẹ)
- **Giao diện ghi chú tối giản đúng kiểu giấy note có ghim:** Mỗi khung ghi chú nổi là một tờ giấy note màu pastel bo góc, viền nét tối giản và có chiếc ghim (push-pin) nhô lên ở giữa mép trên — không có thanh công cụ rườm rà hay khung cửa sổ Windows nặng nề.
- **Mở nhiều khung ghi chú độc lập cùng lúc:** Đặt tự do ở nhiều vị trí khác nhau trên màn hình, mỗi khung có kích thước riêng.
- **Mặc định luôn nổi trên cùng (Always on Top):** Mọi ghi chú đang mở đều hiển thị đè lên trên các ứng dụng khác cho đến khi người dùng cuộn gọn hoặc ẩn đi.
- **Di chuyển & phóng to/thu nhỏ linh hoạt:** Kéo ở chiếc ghim / mép trên để di chuyển; kéo các cạnh hoặc góc tờ giấy để phóng to/thu nhỏ mượt mà.
- **Hai chế độ thu nhỏ trên từng ghi chú:**
  1. **Cuộn gọn tại chỗ (Roll-up):** Thu gọn tờ giấy thành một dải mỏng có chiếc ghim và dòng tiêu đề ngay tại vị trí cũ để bấm mở lại tức thì.
  2. **Ẩn hẳn khỏi màn hình (Hide):** Ẩn hoàn toàn khung ghi chú để trả lại 100% không gian màn hình; gọi lại bất cứ lúc nào từ cửa sổ quản lý hoặc khay hệ thống.
- **Bộ quản lý & cài đặt tách biệt:** Có biểu tượng ở khay hệ thống (system tray) cùng cửa sổ **RiNotes Manager & Settings** riêng biệt để tạo mới, tìm kiếm, mở lại, xóa ghi chú và chỉnh cài đặt ứng dụng.
- **Lưu trữ cục bộ an toàn:** Tự động lưu nội dung, vị trí, kích thước, trạng thái hiển thị và cài đặt ngay trong thư mục `RiNotes` (ưu tiên chế độ portable) theo cơ chế ghi nguyên tử chống hỏng file.
- **Chừa sẵn không gian phát triển Giai đoạn 2+:** Cấu trúc dữ liệu, cơ chế vẽ cửa sổ và `RichEdit` được thiết kế sẵn để sau này dễ dàng thêm nhiều hình dáng giấy note (viền lượn sóng, giấy xé, đám mây, hình gấu, gáy xoắn, băng dính/kẹp giấy), bảng màu pastel, chỉnh độ trong suốt và danh sách việc cần làm (checklist) mà không phải viết lại hay làm hỏng dữ liệu cũ.

### Ngoài phạm vi Giai đoạn 1 (Để dành cho Giai đoạn 2+)
- Đồng bộ đám mây, tài khoản, chia sẻ nhiều thiết bị.
- Bộ sưu tập nhiều hình dáng giấy note, bảng chọn màu, thanh trượt độ trong suốt và checklist tương tác trên giao diện (đã chừa sẵn trường dữ liệu và kiến trúc, sẽ mở khóa giao diện ở Giai đoạn 2).
- Thanh công cụ định dạng chữ (in đậm/nghiêng, chèn ảnh, Markdown preview).
- Phím tắt toàn hệ thống (global hotkey) hoặc tự động cập nhật.
- Hỗ trợ macOS / Linux.
- Chạy quyền Quản trị viên (Administrator) — ứng dụng luôn chạy ở quyền người dùng thường.

### Điều tuyệt đối tránh (Tiêu chí thất bại)
- **Tốn tài nguyên:** Không dùng WebView2/Electron, không ngốn hàng trăm MB RAM khi chạy nền.
- **Khung ghi chú bị rối mắt:** Ghi chú nổi trên màn hình phải giữ vẻ tối giản như tờ giấy dán có ghim, không nhồi nhét nút bấm thừa.
- **Lỗi gõ tiếng Việt:** Gõ tiếng Việt bằng UniKey / EVKey phải chuẩn 100%, không mất dấu hay nhảy con trỏ.
- **Mất dữ liệu ngoài ý muốn:** Bấm đóng/ẩn một khung ghi chú chỉ *ẩn* chứ tuyệt đối không *xóa*; ghi file xuống đĩa không bao giờ làm hỏng file khi mất điện hoặc tắt đột ngột.
- **Ghi chú bị kẹt ngoài màn hình:** Khi rút màn hình phụ, ghi chú cũ phải tự kéo về vùng hiển thị của màn hình còn lại.

---

## 3. Ràng buộc kỹ thuật

- **Hệ điều hành:** Windows 10 (1903+) và Windows 11, hỗ trợ đa màn hình & độ phóng đại DPI độc lập từng màn hình (`Per-Monitor DPI Awareness V2`).
- **Giới hạn tự nhiên của Windows với Always on Top:** `WS_EX_TOPMOST` nổi trên hầu hết ứng dụng thông thường và cửa sổ toàn màn hình borderless, nhưng không thể đè lên game chạy chế độ fullscreen độc quyền (DirectX/Vulkan exclusive fullscreen).
- **Quyền thực thi:** Chỉ dùng quyền người dùng thông thường.
- **Tổ chức thư mục tập trung:** Toàn bộ mã nguồn, tài liệu và dữ liệu lưu trữ mặc định nằm gọn trong `k:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes\`.
- **Công cụ biên dịch:** Rust MSVC (`rustc 1.101+`), khai báo crate `windows` tập trung một lần ở `Cargo.toml` gốc, bật `undocumented_unsafe_blocks = "deny"` cho toàn bộ dự án.

---

## 4. Các phương án công nghệ đã cân nhắc

| Phương án | Tóm tắt | Đánh đổi |
|---|---|---|
| **1. Thuần Win32 + `RichEdit` gốc (`windows` crate)** *(Đã chọn)* | Workspace Rust 4 crate (`core`, `platform`, `ui`, `app`), gọi trực tiếp Win32 cho cửa sổ nổi có hình dáng tùy biến (`WS_EX_LAYERED`), khay hệ thống và ô nhập liệu `Msftedit.dll` (`RICHEDIT50W`). | **Ưu:** File `.exe` chỉ ~2–5 MB, ăn ~10–15 MB RAM kể cả khi mở nhiều ghi chú, bật tức thì, gõ tiếng Việt chuẩn 100%, kiểm soát tuyệt đối Always on Top, hình dáng chiếc ghim nhô lên và độ trong suốt sau này. **Nhược:** Phải viết mã vẽ giao diện ở tầng thấp hơn (gói gọn `unsafe` ở tầng `platform`/`ui`). |
| **2. Framework UI thuần Rust (`egui` / `eframe`)** | Giao diện vẽ bằng GPU hỗ trợ nhiều cửa sổ nổi và `tray-icon`. | **Ưu:** Gần như không cần `unsafe`, làm các nút/widget tùy chỉnh ở Giai đoạn 2 nhanh. **Nhược:** Tốn RAM hơn (~40–60 MB), file nặng hơn (~10–15 MB) và cần xử lý/kiểm thử kỹ bộ gõ tiếng Việt vì không dùng ô nhập liệu gốc của Windows. |
| **3. Tauri v2 (Rust + WebView2)** | Rust xử lý lõi, giao diện từng khung note viết bằng HTML/CSS trên WebView2. | **Ưu:** Thiết kế giao diện đẹp nhanh, hỗ trợ SVG/Markdown mạnh. **Nhược:** Cần thêm HTML/CSS/JS; mỗi khung ghi chú mở ra tạo thêm gánh nặng WebView2 (~150–300+ MB RAM khi mở 5–10 ghi chú). |

**Quyết định:** Người dùng chọn **Phương án 1** để tối ưu tối đa độ nhẹ, tốc độ và độ ổn định chuẩn Windows.

---

## 5. Trải nghiệm người dùng & Hành vi (Giai đoạn 1)

### 5.1 Khung ghi chú nổi có ghim (Floating Pinned Note)
Mỗi ghi chú đang mở là một cửa sổ Win32 độc lập, hiển thị tối giản như một tờ giấy note dán trên màn hình:
- **Kiểu cửa sổ:** `WS_POPUP | WS_CLIPCHILDREN` kèm cờ mở rộng `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED`.
  - Dùng `SetLayeredWindowAttributes(hwnd, COLORKEY_TRANSPARENT, opacity, LWA_COLORKEY | LWA_ALPHA)` để phần không gian bên ngoài tờ giấy bo góc và chiếc ghim nhô lên hoàn toàn trong suốt, trong khi vẫn nhúng được trình soạn thảo `RICHEDIT50W` bên trong với màu nền trùng màu giấy pastel (`EM_SETBKGNDCOLOR`), đồng thời hỗ trợ sẵn chỉnh độ mờ (`LWA_ALPHA`) cho Giai đoạn 2.
  - Dùng `WS_EX_TOOLWINDOW` để các tờ ghi chú không làm rối thanh Taskbar.
- **Hình thức mặc định Giai đoạn 1 (dựa trên hình mẫu):**
  - Tờ giấy màu vàng kem pastel dịu mắt (`#FFF6CC` — sẵn sàng mở rộng sang hồng, xanh mint, xanh dương pastel ở Giai đoạn 2), viền nét tối giản màu than (`#3A3A3A`, ~2px) và một góc gấp nhẹ ở góc dưới bên phải.
  - Một chiếc **ghim bấm (push-pin)** nhỏ xinh nằm chính giữa mép trên, nhô nhẹ lên khỏi mép giấy.
  - **Không có thanh công cụ cố định:** Giữ bề mặt ghi chú thật sạch sẽ.
- **Thao tác trực tiếp trên khung ghi chú:**
  - **Di chuyển:** Nắm kéo vào chiếc ghim hoặc dải mép trên cùng của tờ giấy (`HTCAPTION`).
  - **Phóng to / Thu nhỏ kích thước:** Kéo các cạnh hoặc góc tờ giấy (`WM_NCHITTEST`), kích thước tối thiểu `200 × 150` DIP khi đang mở rộng.
  - **Cuộn gọn / Mở rộng (Roll-up):** Bấm đúp vào chiếc ghim/mép trên, hoặc bấm vào nút `▾`/`▴` nhỏ gọn chỉ hiện mờ nhẹ ở góc trên bên phải khi di chuột lên mép trên. Khi cuộn gọn, tờ giấy thu lại thành một dải mỏng (~46 DIP tính cả ghim) giữ nguyên vị trí `(x, y)` và hiện dòng tiêu đề ngắn; bấm lại sẽ mở đúng chiều cao cũ.
  - **Ẩn hẳn (Hide):** Bấm nút `×` nhỏ khi di chuột lên mép trên (hoặc chọn *Ẩn ghi chú* trong menu chuột phải). Cửa sổ ẩn đi (`SW_HIDE`) và **không bao giờ xóa nội dung**.
  - **Menu chuột phải nhanh (khi bấm chuột phải vào ghim/viền):** *Tạo ghi chú mới*, *Cuộn gọn / Mở rộng*, *Ẩn ghi chú*, *Mở RiNotes*.
- **Vùng nhập nội dung:**
  - Dùng `RICHEDIT50W` gốc của Windows đặt gọn trong lòng tờ giấy, nền trùng màu giấy pastel.
  - Chế độ văn bản thuần (`TM_PLAINTEXT`), tự động xuống dòng, có thanh cuộn dọc khi chữ dài, hỗ trợ đầy đủ Ctrl+Z/Y/C/V/X/A và bộ gõ tiếng Việt (UniKey/EVKey).
  - **Tự động lưu:** Lưu tự động sau khi ngừng gõ ~400 ms, và lưu ngay lập tức khi rời tiêu điểm (mất focus), cuộn gọn, ẩn hoặc thoát ứng dụng.

### 5.2 Ứng dụng Quản lý & Cài đặt tách biệt (Manager & Settings)
Được xử lý bởi module/bộ điều khiển riêng biệt, tách hoàn toàn khỏi lớp hiển thị nhẹ của từng tờ ghi chú nổi:
- **Biểu tượng khay hệ thống (System Tray — `Shell_NotifyIconW`):**
  - Luôn hiện ở góc dưới bên phải màn hình khi RiNotes đang chạy.
  - **Bấm chuột trái:** Bật/ẩn cửa sổ **RiNotes (Quản lý & Cài đặt)**.
  - **Bấm chuột phải:** Mở menu nhanh gồm *Tạo ghi chú mới*, *Mở quản lý RiNotes*, *Hiện tất cả ghi chú*, *Ẩn tất cả ghi chú*, *Thoát*.
- **Cửa sổ RiNotes (Quản lý & Cài đặt):**
  - Cửa sổ Windows tiêu chuẩn có thể kéo đổi kích thước (không ép luôn nổi trên cùng).
  - **Phần Quản lý ghi chú:**
    - Ô tìm kiếm (lọc trực tiếp theo tiêu đề hoặc nội dung) + nút *Tạo ghi chú mới*.
    - Danh sách tất cả ghi chú hiển thị dòng đầu tiên làm tiêu đề và trạng thái (`Đang mở`, `Đang cuộn gọn`, `Đang ẩn`); bấm vào (hoặc bấm nút *Mở*) để hiện và đưa khung ghi chú đó lên trước; nút *Xóa* có hộp thoại xác nhận trước khi xóa vĩnh viễn.
  - **Phần Cài đặt (bộ xử lý riêng):**
    - Giai đoạn 1: Chỉnh chiều rộng mặc định, chiều cao mặc định, bật/tắt chế độ mặc định *Luôn nổi trên cùng* cho ghi chú mới, và khu vực ghi chú sẵn cho Giai đoạn 2 (chọn kiểu giấy/ghim, bảng màu pastel, độ trong suốt, checklist).
  - Bấm nút `×` trên cửa sổ Quản lý chỉ thu gọn nó về khay hệ thống; ứng dụng vẫn tiếp tục chạy.

### 5.3 Khởi động & Chống mở trùng ứng dụng
- **Lần đầu mở (chưa có ghi chú nào):** Tự động tạo 1 ghi chú mẫu ở góc trên bên phải màn hình chính (`280 × 260` DIP) để người dùng gõ ngay được.
- **Các lần mở sau:** Tự khôi phục các ghi chú đang ở trạng thái `Expanded` hoặc `RolledUp` (tự động nắn lại vị trí nếu màn hình cũ đã tháo). Các ghi chú `Hidden` vẫn giữ nguyên trạng thái ẩn cho tới khi gọi lại.
- **Chống chạy trùng (Single Instance):** Dùng Named Mutex (`Local\RiNotesSingleInstance`). Nếu người dùng bấm mở file `.exe` lần thứ hai khi RiNotes đang chạy, bản mới sẽ gửi tín hiệu để bản đang chạy bật cửa sổ Quản lý RiNotes lên rồi tự thoát.

---

## 6. Mô hình dữ liệu & Khả năng mở rộng (Giai đoạn 2+)

### Vị trí lưu trữ & Độ an toàn
- **Ưu tiên portable ngay trong thư mục `RiNotes`:** Lưu tại `<thư_mục_chạy>/data/notes.json` và `data/settings.json` (hoặc theo biến môi trường `RINOTES_DATA_DIR`). Nếu thư mục chạy không có quyền ghi (ví dụ sau này cài vào `Program Files`), tự động chuyển sang `%LOCALAPPDATA%\RiNotes\`.
- **Ghi file an toàn (Atomic Write):** Ghi ra file `<tên>.tmp`, gọi `sync_all()` đẩy xuống đĩa rồi mới thay thế file đích để tránh hỏng file nếu sập nguồn.
- **Tự phục hồi khi file lỗi:** Nếu `notes.json` bị hỏng định dạng khi khởi động, sao lưu sang `notes.json.bak.<timestamp>`, thông báo nhẹ không làm treo ứng dụng và khởi chạy sạch sẽ mà không ghi đè mất bản sao lưu.

### Cấu trúc `notes.json` (`schema_version: 1`)
```json
{
  "schema_version": 1,
  "notes": [
    {
      "id": "01941234-...",
      "content": "Mua sữa\nGọi điện cho Minh",
      "created_at": 1735458000,
      "updated_at": 1735458120,
      "rect": { "x": 1100, "y": 80, "width": 280, "height": 260 },
      "visibility": "Expanded",
      "was_rolled_up": false,
      "always_on_top": true,
      "style": {
        "shape": "classic_pin",
        "pin_style": "push_pin",
        "theme": "pastel_yellow",
        "opacity": 255
      },
      "kind": "plain_text",
      "checklist": []
    }
  ]
}
```

### Cấu trúc `settings.json` (`schema_version: 1`)
```json
{
  "schema_version": 1,
  "default_width": 280,
  "default_height": 260,
  "default_always_on_top": true,
  "default_style": {
    "shape": "classic_pin",
    "pin_style": "push_pin",
    "theme": "pastel_yellow",
    "opacity": 255
  }
}
```

**Lý do chừa sẵn các trường mở rộng (kèm `#[serde(default)]`):**
- `style.shape`, `style.pin_style`, `style.theme`, `style.opacity`: Giai đoạn 2 thêm nhiều hình tờ giấy (viền lượn, mây, hình gấu, giấy xé), kiểu ghim/băng dính, bảng màu pastel và độ mờ mà không cần chuyển đổi file cũ.
- `kind` & `checklist`: Cho phép ghi chú dạng checklist chạy song song với ghi chú văn bản thuần.
- Tách riêng `settings.json` và logic `settings`: Giữ bộ xử lý cài đặt hoàn toàn độc lập với dữ liệu từng tờ ghi chú.

---

## 7. Kiến trúc mã nguồn Rust

Toàn bộ dự án nằm trong `k:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes\`:

```text
RiNotes/
├── Cargo.toml                  # Cấu hình workspace, khai báo crate `windows` 1 lần, lints, profile tối ưu
├── docs/superpowers/           # Tài liệu thiết kế & kế hoạch triển khai
├── data/                       # Dữ liệu runtime notes.json & settings.json (không đưa lên git)
└── crates/
    ├── core/                   # 100% Rust thuần (KHÔNG phụ thuộc `windows`)
    │   └── src/
    │       ├── model.rs        # Note, NoteRect, NoteStyle, Visibility, NotesFile
    │       ├── settings.rs     # AppSettings, kiểm tra hợp lệ & giá trị mặc định (bộ xử lý cài đặt)
    │       ├── store.rs        # NoteCollection (thêm/sửa/xóa, tìm kiếm, lấy tiêu đề)
    │       ├── geometry.rs     # Nắn tọa độ đa màn hình, tính chiều cao cuộn gọn, xếp lệch note mới
    │       └── debounce.rs     # Bộ trì hoãn lưu tự động (debounce)
    ├── platform/               # Dịch vụ hệ điều hành Win32 (RAII handle, unsafe có chú thích)
    │   └── src/
    │       ├── raii.rs         # Wrapper tự động giải phóng HANDLE, HICON, HMENU, HBRUSH, HPEN, HFONT
    │       ├── storage.rs      # Chọn thư mục portable/AppData, ghi atomic, sao lưu file lỗi
    │       ├── instance.rs     # Named Mutex chống mở trùng + tín hiệu đánh thức
    │       ├── monitors.rs     # Lấy vùng làm việc các màn hình đang kết nối
    │       └── tray.rs         # Biểu tượng khay hệ thống + menu chuột phải
    ├── ui/                     # Cửa sổ Win32 & trình vẽ giao diện
    │   └── src/
    │       ├── theme.rs        # Bảng màu pastel, DPI, bộ vẽ GDI tờ giấy note + chiếc ghim
    │       ├── note_win.rs     # Cửa sổ ghi chú nổi (WS_EX_LAYERED + RichEdit)
    │       ├── mgr_win.rs      # Cửa sổ Quản lý & Cài đặt RiNotes tách biệt
    │       └── controller.rs   # Điều phối giữa các note nổi, cửa sổ Quản lý/Cài đặt, core & platform
    └── app/                    # File chạy mỏng (`#![windows_subsystem = "windows"]`)
        └── src/main.rs         # Khởi tạo DPI V2, kiểm tra single-instance, nạp dữ liệu, chạy vòng lặp
```

### Tiêu chuẩn kỹ thuật & Kiểm thử
- **Tránh biên dịch trùng `windows`:** Toàn bộ feature của `windows` khai báo một lần duy nhất ở `[workspace.dependencies]` để giảm RAM khi build.
- **An toàn bộ nhớ:** Bật `[workspace.lints.clippy] undocumented_unsafe_blocks = "deny"`; mọi khối `unsafe` đều có giải thích `// SAFETY:` cụ thể và tài nguyên Win32 được bọc bằng RAII `Drop`.
- **Unit test chạy siêu nhanh (<2 giây):** `crates/core` có đầy đủ test cho serialization, cài đặt, cắt tiêu đề tiếng Việt UTF-8, tìm kiếm, chuyển trạng thái cuộn gọn/ẩn/hiện và nắn tọa độ đa màn hình qua `cargo test -p rinotes-core --lib`.
- **Tối ưu bản phát hành:** `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`.

---

## 8. Các chi tiết nhỏ để linh hoạt lúc lập trình

- Tọa độ vẽ chi tiết của tờ giấy bo góc, nếp gấp góc và chiếc ghim bằng GDI ở Giai đoạn 1.
- Mã thông điệp nội bộ Win32 (`WM_APP + N`) và mã ID các control.
- Định dạng mã ID cho từng ghi chú (UUID hoặc timestamp kèm số ngẫu nhiên).
- Cách bố trí chi tiết các control gốc Windows bên trong cửa sổ Quản lý & Cài đặt.
