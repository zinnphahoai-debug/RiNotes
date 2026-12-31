# Chính sách bảo mật (Security Policy) — RiNotes

## 1. Phiên bản được hỗ trợ

Dự án hiện được duy trì bởi cá nhân với mục đích phi thương mại. Các bản vá bảo mật chỉ áp dụng cho nhánh chính và phiên bản ổn định mới nhất:

| Phiên bản | Trạng thái hỗ trợ |
| :--- | :--- |
| `0.6.1` (mới nhất) | Được hỗ trợ |
| `< 0.6.1` | Không còn hỗ trợ — vui lòng cập nhật |

## 2. Cách báo cáo lỗ hổng bảo mật

Nếu bạn phát hiện lỗ hổng bảo mật trong `RiNotes`, **vui lòng không công khai chi tiết khai thác (PoC) trong Issue công khai**.

- **Kênh ưu tiên:** Gửi báo cáo riêng qua **GitHub Security Advisories** (`Security → Advisories → Report a vulnerability`) tại:
  `https://github.com/zinnphahoai-debug/RiNotes/security/advisories/new`
- **Nếu kênh báo cáo riêng chưa khả dụng:** Mở một Issue ngắn gọn chỉ ghi tiêu đề cần liên hệ bảo mật (không đăng mã khai thác hay dữ liệu nhạy cảm) để trao đổi kênh riêng.
- **Nội dung nên có:** Phiên bản `RiNotes` và Windows đang dùng, mô tả ngắn vấn đề, các bước tái hiện và tác động dự kiến.
- **Thời gian phản hồi:** Do là dự án cá nhân phi thương mại, mình sẽ cố gắng phản hồi trong vòng **7 ngày** khi có điều kiện. Dự án **không** có chương trình thưởng lỗi (bug bounty) hay cam kết SLA thương mại.

## 3. Lưu ý an toàn cho người dùng hiện tại (`v0.6.1`)

- **Chỉ tải từ nguồn chính thức:** Chỉ tải `RiNotes-Setup.exe` và `rinotes.exe` tại trang [GitHub Releases chính thức](https://github.com/zinnphahoai-debug/RiNotes/releases). Không tải từ các trang chia sẻ lại của bên thứ ba.
- **Về cảnh báo Windows SmartScreen (chưa ký số):** Ở phiên bản `v0.6.1`, file thực thi `.exe` **chưa được ký số Authenticode**, nên Windows có thể hiển thị cảnh báo *"Windows protected your PC"*. Bạn có thể tự đối chiếu mã băm **SHA-256** trước khi chạy bằng PowerShell:
  ```powershell
  Get-FileHash .\RiNotes-Setup.exe -Algorithm SHA256
  ```
  và so sánh với tệp `SHA256SUMS.txt` (hoặc trường `digest` `sha256:...`) trên GitHub Releases.
- **Mã nguồn & build minh bạch:** Toàn bộ mã nguồn công khai và bản phát hành được biên dịch tự động qua GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)).
- **Chính sách ký số:** Xem [`CODE_SIGNING_POLICY.md`](CODE_SIGNING_POLICY.md) và hướng dẫn [`docs/SIGNING_GUIDE.md`](docs/SIGNING_GUIDE.md).
- **Dữ liệu ghi chú:** Mặc định lưu JSON thuần; từ `v0.6.1` có tùy chọn **Mã hóa ghi chú (Windows DPAPI)** trong Cài đặt. Vẫn không khuyến nghị lưu mật khẩu, khóa bí mật hoặc thông tin tài chính/cá nhân nhạy cảm trong ghi chú (xem chi tiết trong [`PRIVACY.md`](PRIVACY.md)).
- **Cơ chế cập nhật tự động:** Ứng dụng chỉ kết nối HTTPS (TLS 1.2/1.3) tới `api.github.com` và `github.com/zinnphahoai-debug/RiNotes/releases/download/`, kiểm tra header PE (`MZ`), giới hạn dung lượng 32 MB, lưu tạm tại `%LOCALAPPDATA%\RiNotes\updates\` (từ chối symlink/reparse point), xác minh lại SHA-256 ngay trước khi chạy bản cập nhật, và **tự động kiểm tra chữ ký Authenticode (`WinVerifyTrust`) + khớp `Issuer`/`Subject`** khi bản đang chạy đã được ký số *(từ `v0.6.1`)*.

## 4. Phạm vi đánh giá

- **Thuộc phạm vi:** Mã nguồn trong kho này (`crates/*`), bộ cài/gỡ cài đặt `RiNotes-Setup.exe`, cơ chế lưu trữ file cục bộ, cơ chế cập nhật từ GitHub Releases và quy trình build CI/CD.
- **Ngoài phạm vi:** Truy cập vật lý hoặc malware đã chiếm quyền tài khoản Windows của người dùng; mất dữ liệu do chỉnh sửa thủ công file JSON.
