# Đóng góp cho UniKey Telex

Cảm ơn bạn đã quan tâm. Báo lỗi, góp ý hay gửi mã đều được hoan nghênh. Có gì chưa rõ, cứ [hỏi tôi](https://github.com/dangitcntt55-a11y/unikey-telex/issues/new?template=cau-hoi.yml).

## Báo lỗi gõ

Lỗi gõ dễ sửa nhất khi biết chính xác từng phím. Hãy dùng [mẫu báo lỗi](https://github.com/dangitcntt55-a11y/unikey-telex/issues/new?template=bao-loi.yml) và ghi: các phím đã bấm, chữ nhận được, chữ mong muốn, chương trình đang dùng.

Bị double chữ thì bấm `Ctrl+Shift+F9` ngay lúc đó rồi gửi kèm `loi-go.txt`. File này không chứa chữ bạn đã gõ.

## Chuẩn bị máy

Cần Windows 10 hoặc 11 bản 64-bit, Git, Rust và MinGW-w64 (dùng `gcc` và `windres`):

```powershell
winget install BrechtSanders.WinLibs.POSIX.UCRT
winget install Rustlang.Rustup
rustup set default-host x86_64-pc-windows-gnu
rustup toolchain install stable --profile minimal
rustup default stable-x86_64-pc-windows-gnu
```

Mở lại cửa sổ dòng lệnh, rồi chạy:

```bat
build.bat test
```

## Gửi mã

1. Với thay đổi lớn, hãy mở issue để trao đổi trước, tránh mất công.
2. Tạo nhánh từ `main`, mỗi pull request làm một việc.
3. Sửa lỗi gõ thì thêm một kiểm thử mà trước khi sửa nó thất bại.
4. `build.bat test` phải chạy qua hết.

Vài điều cần biết:

- `engine` không có mã `unsafe` và phải giữ như vậy.
- Có hai đường gõ: hook bàn phím (`core/src/hook.rs`) và TSF (`dll/src/tip.rs`). Sửa cách gõ thì kiểm tra cả hai.
- `core/tests/eval.rs` gõ hàng triệu tổ hợp phím và so với quy luật của Telex. `dll/tests/controls.rs` gõ vào các ô nhập thật của Windows. Lỗi ngẫu nhiên in ra một số; đặt `UK_SEED` bằng số đó để chạy lại đúng lỗi ấy.
- `core/tests/recordings` ghi lại hành vi đã chốt. Chỉ sửa khi cố ý đổi hành vi, và nói rõ lý do trong pull request.
- Đừng đổi kiểu xuống dòng của file: các bản ghi dùng LF, file `.bat` và `bin/HuongDan.txt` dùng CRLF.
- Dự án chỉ làm Telex và Unicode. VNI, VIQR, gõ tắt và chuyển bảng mã nằm ngoài phạm vi.

## Giấy phép của phần đóng góp

Khi gửi mã, bạn đồng ý phát hành phần đó theo GNU GPL phiên bản 2 hoặc mới hơn, và xác nhận bạn có quyền làm vậy.
