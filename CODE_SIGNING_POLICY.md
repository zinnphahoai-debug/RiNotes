# Chính sách ký số mã nguồn (Code Signing Policy) — RiNotes

*Cập nhật lần cuối: 01/01/2027*

> **Trạng thái hiện tại:** Chưa kích hoạt ký số Authenticode. Các bản phát hành hiện tại (đến `v0.6.1`) chưa được ký số. Tài liệu này được chuẩn bị sẵn để phục vụ nộp hồ sơ ký số mã nguồn mở (ví dụ **SignPath Foundation**) hoặc chứng thư cá nhân trong giai đoạn tiếp theo, và sẽ được cập nhật ngay khi chứng thư được cấp.

## 1. Mục đích & Nguyên tắc

- Chứng minh tệp thực thi (`RiNotes-Setup.exe`, `rinotes.exe`) phân phối chính thức trên [GitHub Releases](https://github.com/zinnphahoai-debug/RiNotes/releases) được biên dịch trực tiếp từ mã nguồn công khai trong kho này.
- Bảo vệ người dùng khỏi việc giả mạo tệp cài đặt và giảm cảnh báo Microsoft Defender SmartScreen.
- `RiNotes` là phần mềm mã nguồn mở phi thương mại phát hành theo giấy phép **[MIT](LICENSE)** — không chèn quảng cáo, không theo dõi người dùng (telemetry), không chứa mã độc.

## 2. Phạm vi tệp sẽ được ký số

- `RiNotes-Setup.exe` (bộ cài đặt / gỡ cài đặt)
- `rinotes.exe` (tệp thực thi chính của ứng dụng)

Chỉ các bản build được tạo từ **GitHub Actions workflow chính thức** ([`.github/workflows/release.yml`](.github/workflows/release.yml)) trên nhánh `main` đã bảo vệ và tag phát hành `v*` mới được phép ký số.

## 3. Vai trò & Trách nhiệm (Team Roles)

- **Committer / Reviewer:** `zinnphahoai-debug`
- **Approver (Phê duyệt phát hành & ký số):** `zinnphahoai-debug`

*(Khi có thêm cộng tác viên gửi Pull Request trong tương lai, toàn bộ thay đổi phải được người duy trì review và vượt qua `cargo test`, `cargo clippy` và `cargo audit` trước khi merge/phát hành.)*

## 4. Liên kết liên quan

- **Quyền riêng tư:** [`PRIVACY.md`](PRIVACY.md)
- **Bảo mật & báo cáo lỗ hổng:** [`SECURITY.md`](SECURITY.md)
- **Hướng dẫn triển khai các lộ trình ký số:** [`docs/SIGNING_GUIDE.md`](docs/SIGNING_GUIDE.md)
- **Giấy phép & thành phần bên thứ ba:** [`LICENSE`](LICENSE) · [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)
