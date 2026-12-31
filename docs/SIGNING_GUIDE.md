# Hướng dẫn Ký số & Phát hành uy tín (P2) — RiNotes

Từ `v0.6.1`, [`crates/platform/src/updater.rs`](../crates/platform/src/updater.rs) đã tích hợp sẵn cơ chế **tự động xác thực Authenticode (`WinVerifyTrust`)**:
- Khi bản `rinotes.exe` đang chạy **chưa ký số**: updater dùng HTTPS (TLS 1.2/1.3) + SHA-256 (kiểm tra 2 lần) + chặn symlink/reparse point để không làm gián đoạn người dùng hiện tại.
- Ngay khi bạn phát hành bản **đã ký số hợp lệ**, mọi bản cập nhật sau đó sẽ **tự động bắt buộc** tệp mới cũng phải có chữ ký Authenticode hợp lệ, chưa thu hồi, và khớp cùng `Issuer` + `Subject` với bản đang chạy.

> **Lưu ý quan trọng:** Chỉ ký số **bản `rinotes.exe` bên trong TRƯỚC**, rồi mới chạy `cargo build --release -p rinotes-setup` để nhúng `rinotes.exe` đã ký vào bộ cài, sau đó ký tiếp **`RiNotes-Setup.exe`**. Như vậy cả hai file đều có chữ ký hợp lệ!

---

## Lộ trình A — SignPath Foundation *(Miễn phí cho mã nguồn mở)*

- **Tên Publisher hiển thị:** `SignPath Foundation`
- **Điều kiện:** Repo công khai, giấy phép OSI ([`MIT`](../LICENSE)), có [`CODE_SIGNING_POLICY.md`](../CODE_SIGNING_POLICY.md), build minh bạch qua GitHub Actions, không thương mại/dual-license.
- **Các bước:**
  1. Bật **2FA**, **Branch Protection** cho `main` và **Tag Ruleset** cho `v*`.
  2. Push toàn bộ thay đổi P0 + P1 + P2 lên GitHub và đảm bảo CI xanh.
  3. Đăng ký tại `https://signpath.org/` → gửi URL repo, URL Releases và liên kết `CODE_SIGNING_POLICY.md`.
  4. Sau khi được duyệt, cấu hình GitHub secret (`SIGNPATH_API_TOKEN`) và thêm bước ký vào job `build-artifacts` (trước khi tạo `SHA256SUMS.txt`).
  5. Cập nhật trạng thái trong `CODE_SIGNING_POLICY.md` kèm dòng ghi công SignPath Foundation.

---

## Lộ trình B — Certum Open Source Code Signing *(~€49/năm, hiện tên cá nhân của bạn)*

- **Tên Publisher hiển thị:** `Open Source Developer, <Tên thật của bạn>`
- **Điều kiện:** Cá nhân phát triển dự án mã nguồn mở phi thương mại (sẽ bị thu hồi nếu dùng cho phần mềm thương mại). Cần xác minh CCCD/hộ chiếu với Certum.
- **Các bước:**
  1. Đăng ký gói *Open Source Code Signing* (Cloud Signing / SimplySign để không cần USB token vật lý).
  2. Ký hai tệp phát hành bằng `signtool.exe` (kèm timestamp server RFC 3161):
     ```powershell
     signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 target\release\rinotes.exe
     # rebuild rinotes-setup sau khi ký rinotes.exe, rồi ký RiNotes-Setup.exe:
     signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 target\release\RiNotes-Setup.exe
     signtool verify /pa /v target\release\rinotes.exe target\release\RiNotes-Setup.exe
     ```
  3. Tạo lại `SHA256SUMS.txt` **sau khi ký** rồi phát hành lên GitHub Releases.

---

## Lộ trình C — Đóng gói MSIX & đăng Microsoft Store *(Miễn phí)*

- **Tên Publisher hiển thị:** Tên nhà phát triển của bạn trên Microsoft Store.
- **Ưu điểm:** Không mất phí đăng ký tài khoản cá nhân (theo chính sách 2026), Store **tự ký miễn phí** cho gói `.msix` và gần như không gặp cảnh báo SmartScreen.
- **Lưu ý:** Chữ ký Store chỉ áp dụng cho bản tải từ Microsoft Store (không ký bản `.exe` tải lẻ trên GitHub). Ngoài ra cần đóng gói `rinotes.exe` thành `.msix` bằng `MakeAppx.exe` kèm `AppxManifest.xml` (nên tắt tự động check update từ GitHub khi chạy bản Store để tránh xung đột chính sách Store).

---

## Giảm báo nhầm Windows Defender (khi chưa có chữ ký số)

1. Đính kèm `SHA256SUMS.txt` trong mỗi GitHub Release.
2. Quét thử trên VirusTotal và gắn liên kết kết quả vào Release notes.
3. Nếu Defender báo nhầm (false positive), gửi mẫu tệp tại: `https://www.microsoft.com/en-us/wdsi/filesubmission`.
