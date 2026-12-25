<div align="center">

<img src="docs/images/logo.svg" width="112" alt="Logo UniKey Telex">

# UniKey Telex

**Bộ gõ tiếng Việt cho Windows 10 và 11: gọn nhẹ, gõ Telex, không bị double chữ.**

[![Kiểm thử](https://github.com/dangitcntt55-a11y/unikey-telex/actions/workflows/kiem-thu.yml/badge.svg)](https://github.com/dangitcntt55-a11y/unikey-telex/actions/workflows/kiem-thu.yml)
[![Bản mới nhất](https://img.shields.io/github/v/release/dangitcntt55-a11y/unikey-telex?label=b%E1%BA%A3n%20m%E1%BB%9Bi%20nh%E1%BA%A5t&color=B5062F)](https://github.com/dangitcntt55-a11y/unikey-telex/releases/latest)
[![Giấy phép GPL v2 trở lên](https://img.shields.io/badge/gi%E1%BA%A5y%20ph%C3%A9p-GPL--2.0--or--later-0067C0)](LICENSE)
![Windows 10 và 11, 64-bit](https://img.shields.io/badge/Windows-10%20%7C%2011%20(64--bit)-1240A0)

[**Tải về**](https://github.com/dangitcntt55-a11y/unikey-telex/releases/latest) ·
[Hướng dẫn](bin/HuongDan.txt) ·
[Có gì mới](CHANGELOG.md) ·
[Hỏi đáp, báo lỗi](https://github.com/dangitcntt55-a11y/unikey-telex/issues/new/choose) ·
[Giấy phép](#giấy-phép)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/cai-dat-toi.png">
  <img src="docs/images/cai-dat-sang.png" width="720" alt="Bảng cài đặt của UniKey Telex: các công tắc ở bên trái, phím tắt ở bên phải, ô gõ thử ở dưới">
</picture>

</div>

> [!NOTE]
> Đây là bản viết lại bằng Rust (năm 2026) từ mã nguồn mở UniKey 3.62 của tác giả Phạm Kim Long.
> Đây **không phải** bản phát hành chính thức của unikey.org.

## Điểm nổi bật

- **Không double chữ.** Dùng TSF, cách nhập liệu chính thức của Windows, nên không phải gửi phím xoá rồi gõ lại. Chương trình không hỗ trợ TSF thì tự chuyển về kiểu cũ.
- **Hiểu game.** Khi chơi, mọi phím để nguyên cho game; mở khung chat thì gõ được dấu. Có sẵn phím chat của nhiều game.
- **Gõ lẫn tiếng Anh.** `window`, `password`, `error` tự trở lại đúng như đã gõ.
- **Sửa từ đã gõ xong.** Đặt con trỏ sau "tiêng", bấm `s` là thành "tiếng".
- **Quên bật tiếng Việt?** `Ctrl+Shift+F6` đổi "tieengs vieetj" vừa gõ thành "tiếng việt".
- **Nhớ chế độ Việt/Anh của từng chương trình.** VS Code tiếng Anh, Zalo tiếng Việt.
- **Riêng tư.** Không có mã nào kết nối mạng và không lưu văn bản bạn gõ. Chỉ các từ tiếng Anh đã nhớ và cài đặt được lưu, ngay trên máy của bạn.

Chương trình chỉ hỗ trợ **Telex** và **Unicode**. Nếu bạn cần VNI, VIQR hay các bảng mã cũ, hãy dùng bộ gõ khác.

## Cài đặt

1. Thoát bộ gõ đang dùng (UniKey, EVKey, OpenKey).
2. Tải `UniKeyTelex-Setup.exe` ở [bản phát hành mới nhất](https://github.com/dangitcntt55-a11y/unikey-telex/releases/latest), chạy rồi bấm **Cài đặt**.
3. Đóng rồi mở lại các chương trình đang mở, như trình duyệt, Discord, VS Code.

File cài đặt chưa có chữ ký số nên Windows có thể cảnh báo. Hãy chỉ tải từ trang này và so mã SHA-256 với mã ghi trong bản phát hành:

```powershell
Get-FileHash .\UniKeyTelex-Setup.exe
```

Nếu khớp, bấm **More info**, rồi **Run anyway**. Để gỡ: **Settings → Apps → Installed apps → UniKey Telex → Uninstall**.

## Cách gõ và phím tắt

| Gõ | Được | | Gõ | Được |
|---|---|---|---|---|
| `s` `f` `r` `x` `j` | sắc, huyền, hỏi, ngã, nặng | | `aw` | ă |
| `z` | xoá dấu | | `ow` `uw` | ơ, ư |
| `aa` `ee` `oo` | â, ê, ô | | `dd` | đ |

Đặt phím dấu ở đâu trong từ cũng được: `toans`, `tosan` và `toasn` đều ra "toán".

| Phím tắt | Việc |
|---|---|
| `Ctrl+Shift` (hoặc `Alt+Z`) | Chuyển Việt/Anh |
| `Ctrl+Shift+F5` | Mở bảng cài đặt |
| `Ctrl+Shift+F6` | Thêm dấu cho đoạn vừa gõ |
| `Ctrl+Shift+F7` | Trong game: bật, tắt gõ dấu để chat |
| `Ctrl+Shift+F8` | Đánh dấu chương trình là game, hoặc bỏ đánh dấu |
| `Ctrl+Shift+F9` | Ghi lại lỗi gõ vừa xảy ra |

Xem đầy đủ trong [hướng dẫn sử dụng](bin/HuongDan.txt).

## Tự build

Cần [Rust](https://rustup.rs) (`x86_64-pc-windows-gnu`) và MinGW-w64. Các bước cài hai công cụ này nằm trong [CONTRIBUTING.md](CONTRIBUTING.md).

```bat
build.bat        rem tạo bin\UniKeyGame.exe và bin\UniKeyTSF.dll
build.bat test   rem build rồi chạy toàn bộ kiểm thử
build.bat dist   rem tạo file cài đặt trong dist\
```

| Thư mục | Nội dung |
|---|---|
| [engine/](engine) | Mỗi phím làm gì với một từ. Không có mã `unsafe` |
| [core/](core) | Phím tắt, khung chat, nhận biết game, phối hợp giữa hook và TSF |
| [app/](app) | Chương trình chính: hook bàn phím, biểu tượng, bảng cài đặt |
| [dll/](dll) | Dịch vụ TSF, dùng ở mọi nơi trừ trong game |
| [install/](install), [setup/](setup) | Cài đặt, gỡ, và file cài đặt duy nhất |

## Liên hệ

**Có bất kỳ vấn đề hay thắc mắc nào về dự án, bạn cứ liên hệ tôi:**

| Bạn muốn | Hãy vào |
|---|---|
| Hỏi cách dùng, hỏi về mã nguồn hay giấy phép | [Đặt câu hỏi](https://github.com/dangitcntt55-a11y/unikey-telex/issues/new?template=cau-hoi.yml) |
| Báo lỗi gõ | [Báo lỗi](https://github.com/dangitcntt55-a11y/unikey-telex/issues/new?template=bao-loi.yml) |
| Đề xuất tính năng | [Đề xuất](https://github.com/dangitcntt55-a11y/unikey-telex/issues/new?template=de-xuat.yml) |
| Báo lỗ hổng bảo mật (kín) | [Báo riêng cho tôi](https://github.com/dangitcntt55-a11y/unikey-telex/security/advisories/new) |

Tác giả bản này: [@dangitcntt55-a11y](https://github.com/dangitcntt55-a11y). Xin đừng gửi câu hỏi về bản này cho tác giả UniKey gốc.

## Giấy phép

Phát hành theo **[GNU GPL phiên bản 2](LICENSE), hoặc mới hơn tuỳ bạn chọn**.

- Bản gốc UniKey: Copyright (C) 1998-2005 Phạm Kim Long.
- Bản viết lại này: Copyright (C) 2026 dangitcntt55-a11y.

Nếu bạn phát hành lại chương trình, dù nguyên bản hay đã sửa, GPL **bắt buộc** bạn:

- giữ nguyên thông báo bản quyền và giấy phép;
- cung cấp toàn bộ mã nguồn tương ứng, cũng theo GPL. **Không được đóng mã** hay đưa vào phần mềm độc quyền;
- ghi rõ bạn đã sửa file nào và ngày sửa.

Vi phạm các điều trên thì mất quyền sao chép, sửa và phát hành mã nguồn này. GPL không cấm thu tiền, nhưng ai nhận chương trình từ bạn đều có quyền nhận mã nguồn và phát lại miễn phí.

**Lời đề nghị của tôi** (không phải điều khoản thêm vào giấy phép): dự án làm ra để mọi người dùng miễn phí. Xin đừng đem bán lại, và hãy [liên hệ tôi](#liên-hệ) trước nếu bạn định dùng nó trong việc kinh doanh.

Chi tiết và các thành phần của bên thứ ba: [NOTICE.md](NOTICE.md). Chương trình được cung cấp nguyên trạng, **không có bảo hành**.

---

<details>
<summary><b>English</b></summary>

UniKey Telex is a small Vietnamese keyboard for 64-bit Windows 10 and 11, with the Telex input method and Unicode only. It is a 2026 rewrite in Rust of the open source UniKey 3.62 by Pham Kim Long, and **not** an official release of unikey.org.

It types through the Text Services Framework, so letters are not doubled, and through a keyboard hook in the chat boxes of games. It contains no networking code and does not store the text you type.

- Download: [latest release](https://github.com/dangitcntt55-a11y/unikey-telex/releases/latest)
- Questions and problems of any kind: [open an issue](https://github.com/dangitcntt55-a11y/unikey-telex/issues/new/choose), in Vietnamese or English
- License: [GPL-2.0-or-later](LICENSE). Anyone who redistributes it, changed or not, must keep the notices and provide the complete source code under the GPL. See [NOTICE.md](NOTICE.md)

</details>
