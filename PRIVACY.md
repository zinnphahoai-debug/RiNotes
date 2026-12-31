# Chính sách quyền riêng tư (Privacy Policy) — RiNotes

*Cập nhật lần cuối: 01/01/2027 (áp dụng cho `RiNotes` v0.6.1)*

`RiNotes` là dự án cá nhân, **phi thương mại** và **mã nguồn mở**, được xây dựng theo nguyên tắc **lưu trữ cục bộ (local-first)** và tối thiểu hóa dữ liệu.

## 1. Dữ liệu ứng dụng KHÔNG thu thập

`RiNotes` **không** có máy chủ riêng, **không** yêu cầu tài khoản, **không** quảng cáo và **không** tích hợp công cụ theo dõi (analytics/telemetry). Tác giả **không** thu thập, đọc, lưu trữ, mua bán hay chia sẻ:

- Nội dung ghi chú của bạn.
- Cài đặt giao diện hoặc thói quen sử dụng.
- Thông tin định danh cá nhân (tên, email, số điện thoại, định vị).
- Danh sách cửa sổ hoặc nội dung màn hình (tính năng *Tự động ẩn thông minh* chỉ đọc cục bộ tọa độ hình chữ nhật và tên lớp cửa sổ Windows trên RAM để xác định ghi chú có bị che hay không, và **không** lưu hay gửi ra ngoài).

## 2. Dữ liệu lưu trữ trên máy tính của bạn

Toàn bộ ghi chú và cài đặt được lưu **cục bộ** trên thiết bị Windows của bạn tại:

- `%LOCALAPPDATA%\RiNotes\notes.json` (nội dung ghi chú)
- `%LOCALAPPDATA%\RiNotes\settings.json` (tùy chọn cài đặt)
- `%LOCALAPPDATA%\RiNotes\*.bak.<timestamp>` (bản sao lưu tự động nếu file JSON bị lỗi định dạng)
- *(Nếu thiết lập biến môi trường `RINOTES_DATA_DIR`, dữ liệu sẽ được lưu tại thư mục đó. Với bản portable cũ từng tạo thư mục `data\` cạnh `rinotes.exe`, ứng dụng sẽ sao chép một lần sang `%LOCALAPPDATA%\RiNotes\` nếu chưa tồn tại.)*

> **Lưu ý về mã hóa ghi chú:** Mặc định `notes.json` được lưu dưới dạng **văn bản thuần (plaintext)** để dễ sao lưu và di chuyển giữa các máy. Bất kỳ tiến trình nào chạy dưới cùng tài khoản Windows đều đọc được khi chưa bật mã hóa. Từ `v0.6.1`, bạn có thể bật tùy chọn **Mã hóa ghi chú (Windows DPAPI)** trong **Cài đặt** *(lưu ý: tệp đã mã hóa chỉ giải mã được trên đúng tài khoản Windows và máy hiện tại; hãy tắt mã hóa hoặc sao lưu văn bản trước khi cài lại Windows/chuyển máy)*. Dù bật hay tắt, vui lòng **không** lưu mật khẩu, mã OTP, thông tin thẻ ngân hàng, CCCD hoặc khóa API trong ghi chú.

## 3. Kết nối mạng (Kiểm tra cập nhật)

Kết nối mạng **duy nhất** của `RiNotes` là tính năng kiểm tra phiên bản mới thông qua GitHub Releases API (chỉ dùng **HTTPS / TLS 1.2–1.3**):

- **Địa chỉ:** `https://api.github.com/repos/zinnphahoai-debug/RiNotes/releases/latest` (và tải bản cập nhật từ `https://github.com/zinnphahoai-debug/RiNotes/releases/download/...` khi bạn xác nhận cập nhật).
- **Tần suất:** Tự động kiểm tra sau khi mở ứng dụng khoảng **3 giây**, lặp lại mỗi **6 giờ**, hoặc khi bạn chủ động bấm kiểm tra trong Cài đặt.
- **Dữ liệu kỹ thuật phát sinh:** Ứng dụng **không** gửi nội dung ghi chú hay cài đặt; tuy nhiên theo giao thức HTTP/HTTPS thông thường, máy chủ GitHub (Microsoft) sẽ tiếp nhận **địa chỉ IP** và chuỗi `User-Agent: RiNotes/<phiên bản>`. Việc xử lý log truy cập của GitHub tuân theo [Chính sách quyền riêng tư của GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
- **Tùy chọn tắt/bật:** Từ `v0.6.1`, bạn có thể bật hoặc tắt *Tự động kiểm tra cập nhật* ngay trong **Cài đặt**; khi tắt, ứng dụng chỉ kết nối khi bạn chủ động bấm **Kiểm tra**.

## 4. Cách xóa toàn bộ dữ liệu

Bạn có toàn quyền xóa dữ liệu bất kỳ lúc nào:

1. Gỡ cài đặt `RiNotes` trong **Windows Settings → Apps → Installed apps** và chọn **Yes** khi trình gỡ hỏi xóa toàn bộ ghi chú và cài đặt.
2. Hoặc xóa thủ công thư mục `%LOCALAPPDATA%\RiNotes\` (và thư mục `data\` cũ cạnh `rinotes.exe` nếu có).

## 5. Phù hợp với pháp luật bảo vệ dữ liệu cá nhân

Theo **Luật Bảo vệ dữ liệu cá nhân số 91/2025/QH15** và **Nghị định 356/2025/NĐ-CP** của Việt Nam (có hiệu lực từ ngày `01/01/2026`), `RiNotes` được thiết kế để tác giả **không** thu thập hay xử lý dữ liệu cá nhân trên máy chủ bên ngoài thiết bị của bạn. Bạn có thể tự kiểm tra toàn bộ mã nguồn công khai tại [GitHub Repository](https://github.com/zinnphahoai-debug/RiNotes).

## 6. Liên hệ

Nếu có thắc mắc về quyền riêng tư, vui lòng mở issue tại [GitHub Issues](https://github.com/zinnphahoai-debug/RiNotes/issues) *(không đính kèm nội dung ghi chú hoặc thông tin cá nhân nhạy cảm)*.
