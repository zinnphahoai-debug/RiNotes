# Thông báo giấy phép bên thứ ba (Third-Party Notices)

Mã nguồn gốc của `RiNotes` được phân phối theo giấy phép **MIT** (xem [`LICENSE`](LICENSE)).

Khi phân phối tệp nhị phân (`rinotes.exe`, `RiNotes-Setup.exe`), ứng dụng bao gồm các thư viện Rust mã nguồn mở liệt kê dưới đây theo đúng phiên bản trong [`Cargo.lock`](Cargo.lock). Với các thư viện cấp phép kép (`MIT OR Apache-2.0` hoặc `Unlicense OR MIT`), `RiNotes` sử dụng tùy chọn **MIT**; riêng `unicode-ident` tuân thủ đồng thời giấy phép **MIT** (hoặc Apache-2.0) và **Unicode-3.0**.

## Danh sách thư viện phụ thuộc (crates.io)

| Crate | Phiên bản | Giấy phép (SPDX) | Kho mã nguồn |
| :--- | :--- | :--- | :--- |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa |
| `memchr` | `2.8.4` | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr |
| `proc-macro2` | `1.0.113` | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro2 |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | https://github.com/dtolnay/quote |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_core` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn` | `3.0.12` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/dtolnay/unicode-ident |
| `windows` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-collections` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-core` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-future` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-implement` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-interface` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-link` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-numerics` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-reference` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-result` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-strings` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-threading` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-time` | `0.101.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `zmij` | `1.0.23` | `MIT` | https://github.com/dtolnay/zmij |

*(Không có thư viện nào thuộc nhóm copyleft GPL/AGPL/LGPL. Mỗi khi cập nhật `Cargo.lock`, cần rà soát và cập nhật lại bảng này hoặc sinh tự động bằng công cụ như `cargo-license` / `cargo-about`.)*

## Tóm tắt điều khoản giấy phép

### MIT License

Văn bản chuẩn giấy phép MIT áp dụng cho các crate trên *(thông báo bản quyền gốc của từng tác giả/dự án được lưu tại kho mã nguồn tương ứng liệt kê trong bảng)*:

> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

### Các giấy phép liên quan khác

- **Unicode-3.0** (`unicode-ident`): https://www.unicode.org/license.txt *(bản quyền © Unicode, Inc. — điều khoản dữ liệu Unicode đi kèm bảng dữ liệu được sinh sẵn trong `unicode-ident`)*
- **Apache License 2.0**: https://www.apache.org/licenses/LICENSE-2.0
- **The Unlicense** (`memchr`): https://unlicense.org/

## Nhãn hiệu & tài nguyên

- Windows, Win32, Direct2D, DirectWrite là nhãn hiệu hoặc sản phẩm của Microsoft Corporation. `RiNotes` là dự án độc lập và **không** có liên kết chính thức hay được tài trợ bởi Microsoft Corporation, Apple Inc. hoặc tác giả UniKey/EVKey.
