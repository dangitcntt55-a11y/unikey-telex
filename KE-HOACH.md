# Kế hoạch và tình trạng bộ gõ

Mục tiêu, theo thứ tự ưu tiên:

1. Không double chữ, không mất chữ.
2. Không cản trở game, vẫn chat được có dấu.
3. Không treo, không mất bộ gõ sau khi máy ngủ.
4. Mã dễ sửa, có kiểm thử tự động cho mọi lỗi từng gặp.

## Đã quyết định

- Chỉ giữ Telex và Unicode. Bỏ VNI, VIQR, các bảng mã khác, gõ tắt, công cụ chuyển mã, tuỳ chọn kiểu đặt dấu.
- Toàn bộ viết bằng Rust.
- Chống double: dùng TSF ở mọi chương trình, trừ game.
- Mã C++ đã xoá ngày 24/12/2026, sau khi người dùng gõ thử bản Rust và xác nhận ổn. Bản sao: `Uk362-cpp-truoc-khi-chuyen-rust.zip` ở thư mục Downloads.

## Chống double chữ

| Nơi gõ | Cách làm |
|---|---|
| Chương trình thường | TSF thay thẳng chữ trong chương trình, không có phím xoá |
| Chương trình không nhận TSF (32-bit, ứng dụng Store) | Kiểu cũ. Trình duyệt và ứng dụng Electron: gửi phím xoá, chờ 6 ms rồi mới gửi chữ |
| Khung chat trong game | Kiểu cũ, chờ 15 ms. Thêm chữ `cham` trong `ukgame.txt` thì mỗi phím xoá được giữ 20 ms |

Hook và TSF không bao giờ cùng gõ một từ: `core/src/link.rs` mô tả cách chia phím. TSF không làm gì nếu UniKeyGame không chạy.

DLL Rust có mã định danh (GUID) khác DLL C++, vì DLL cũ có thể còn nằm trong chương trình đang mở và tự gõ.

## Kiểm thử

| Kiểm thử | Cách chạy |
|---|---|
| So với bản ghi của bản C++ (đã cập nhật những chỗ đổi có chủ ý ở 4.2.0): hook, khung chat, chia phím với TSF, nhận biết game | `core/tests/replay.rs` |
| TSF thật của Windows trong ô RichEdit, chuyển qua lại với hook lúc ngẫu nhiên | `dll/tests/richedit.rs` |
| Lớp gửi phím của hook, với phím giả | cuối `app/src/keyboard.rs` |
| Bộ xử lý Telex, 442 từ tiếng Anh, mọi âm tiết trong danh sách | `engine/src/tests.rs` |
| Nhớ từ tiếng Anh, file danh sách | cuối `core/src/learned.rs` và `app/src/words.rs` |
| Sửa từ đã gõ, đổi đoạn gõ quên bật tiếng Việt | `core/src/around.rs`, cuối `core/src/hook.rs`, và `dll/tests/richedit.rs` với TSF thật |
| Nhớ chế độ theo chương trình | cuối `core/src/modes.rs` |
| Thay file đang được dùng, lối tắt trong menu Start | cuối `install/src/admin.rs` |

Chạy tất cả: `build.bat test`.

## Gõ thật

- Người dùng đã gõ thử bản Rust và báo ổn (24/12/2026), chưa ghi lại từng chương trình đã thử.
- VS Code: khi gõ bằng TSF, gợi ý lệnh có thể chỉ hiện sau khi gõ xong từ.

## Việc còn lại

1. Sửa lỗi phát hiện được khi dùng hằng ngày.
2. Thử bộ cài đặt trên máy thật: cài, cập nhật, gỡ.
3. Nếu cần: DLL 32-bit cho chương trình 32-bit, chữ ký số.

---

# Kế hoạch phát triển (24/12/2026)

Cả năm giai đoạn đã được duyệt. Giai đoạn 4 chỉ làm bộ cài đặt, theo lựa chọn của người dùng.

Hướng đi: **bộ gõ Telex nhẹ, không bao giờ gõ sai, không cần chỉnh gì.** Mỗi việc mới phải giảm lỗi hoặc giảm thao tác. Không thêm nút nếu chương trình tự làm được.

## Số đo làm căn cứ

| Đo | Kết quả |
|---|---|
| Bộ nhớ riêng | 5,2 MB |
| CPU khi không gõ | Mỗi 2 giây một đợt 5–11 ms, do quét danh sách chương trình để tìm game |
| Từ tiếng Anh hay dùng bị gõ sai khi đang bật tiếng Việt | 103 trong 442 từ thử |
| TSF trên máy đang dùng | Cài đặt ghi là bật, nhưng Windows không còn TSF. UniKey không báo gì. Nguyên nhân: bộ gỡ của bản C++ cũ (`Go-bo.cmd`) được mở lúc 16:18, và bản mới dùng trùng thư mục với bản cũ |

## Giai đoạn 1: chắc chắn hết double

1. TSF tự kiểm tra: mất hoặc hỏng thì báo và đề nghị cài lại. Hiện chương trình chỉ kiểm tra lúc khởi động.
2. Cho biết chương trình đang mở được gõ bằng TSF hay kiểu cũ, ngay ở biểu tượng UniKey.
3. Phím ghi lỗi: khi gặp double, bấm một phím để lưu tên chương trình và các thao tác gửi đi trong vài giây gần nhất. Không lưu chữ đã gõ, chỉ lưu trên máy.
4. Chỉ xem chương trình mới mở thay vì quét lại tất cả.
5. Đưa mã nguồn vào git, để mỗi lần sửa đều quay lại được.
6. TSF nằm ở thư mục riêng `Program Files\UniKey Telex`, bộ gỡ cũ không đụng tới được.

Kết quả ở bản 4.1.0:

| Việc | Kiểm chứng |
|---|---|
| TSF mất thì báo trong khoảng 2 giây, bấm vào để cài lại | Chạy thử trên desktop ẩn, giả lập việc bị gỡ |
| Trạng thái ở biểu tượng và trong menu chuột phải | Menu: chạy thử. Chữ hiện khi để chuột lên biểu tượng: chưa nhìn thấy trên máy thật |
| Ctrl+Shift+F9 ghi `loi-go.txt` | Có test kiểm tra file không chứa chữ đã gõ |
| Quét tìm game | 0,1 ms mỗi lần, trước là 5–11 ms |

Còn phải làm: người dùng cài lại TSF và gõ thử một tuần.

Xong khi: Brave, Discord, VS Code, ONLYOFFICE đều thấy gõ bằng TSF; dùng một tuần không double; CPU khi không gõ dưới 0,1% của một nhân.

## Giai đoạn 2: gõ lẫn tiếng Anh không cần chuyển chế độ

1. Từ có chữ đôi bị mất chữ (`error` ra `eror`, `password` ra `pasword`, `office` ra `ofice`): trả lại đúng phím đã gõ khi kết quả không phải tiếng Việt. Nhóm này là 22 trong 103 từ.
2. Danh sách âm tiết tiếng Việt có thật, để không tạo ra những chữ như `mỏe` (more), `dóe` (does), `kêp` (keep).
3. Từ trùng với tiếng Việt thật (`test` ra `tét`, `car` ra `cả`): không đoán. Nếu người dùng nhiều lần sửa lại cùng một từ thì nhớ từ đó, chỉ lưu trên máy.

Xong khi: không từ tiếng Việt nào trong bộ kiểm thử bị ảnh hưởng, và số từ tiếng Anh sai giảm ít nhất một nửa.

Kết quả ở bản 4.2.0:

| Đo | Trước | Sau |
|---|---|---|
| Từ tiếng Anh sai, 442 từ thử | 103 | 59, còn 29 với 30 từ nhớ sẵn |
| Từ điển tiếng Việt (khoảng 7.700 âm tiết, 4 cách gõ) đổi kết quả | | 3 âm tiết rất hiếm: `dơn` (down), `hẻ` (her), `pẻ` (per) |

Cách làm:

- `engine/src/english.txt`: từ tiếng Anh thông dụng mà Telex biến thành chữ không có thật. Phải là danh sách, vì `tesst` là cách cố ý gõ `test`.
- `engine/src/real.txt`: các vần đi được với từng phụ âm đầu, không xét dấu thanh. Nếu xét cả dấu thanh thì những lỗi hỏi/ngã thường gặp như `sẳn`, `chẵng` sẽ biến thành phím thô.
- Từ trùng tiếng Việt: người dùng đồng ý nhớ sẵn 30 từ mà chữ Việt trùng với nó hiếm gặp (dưới 12 lần trong một triệu chữ). Từ khác được nhớ sau 3 lần sửa, trong `%LOCALAPPDATA%\UniKeyGame\tu-tieng-anh.txt`. Không học từ những chữ kết thúc bằng Enter hoặc Tab, để tránh mật khẩu.

Nguồn đối chiếu: từ điển chính tả của LibreOffice, danh sách từ Viet74K, bảng tần suất từ phụ đề FrequencyWords.

Sửa cùng đợt: TSF đã cài và đang bật nhưng không chương trình nào dùng. UniKey ghi là đã chọn bàn phím TSF cả khi Windows từ chối hoặc bỏ chọn ngay sau đó, rồi không thử lại. Giờ nó kiểm tra lại mỗi lần chuyển chương trình. Người dùng xác nhận Brave đã gõ bằng TSF (24/12/2026).

## Giai đoạn 3: những thứ chỉ TSF mới làm được

1. Sửa dấu ở từ đã gõ xong: đưa con trỏ về cuối từ `tiêng`, bấm `s` ra `tiếng`.
2. Quên bật tiếng Việt: bấm một phím để đổi `tieengs vieetj` thành `tiếng việt`, bấm lần nữa để đổi lại.
3. Nhớ chế độ Việt/Anh theo từng chương trình.

Chương trình không cho đọc chữ quanh con trỏ thì mục 1 và 2 không hoạt động ở đó. Phải thử từng chương trình trước khi làm chính thức.

Đã làm ở bản 4.3.0:

| Việc | Cách làm |
|---|---|
| Sửa dấu | DLL đọc tối đa 11 ký tự trước con trỏ, chỉ khi bắt đầu một từ bằng phím dấu. Chỉ nhận từ đó nếu phím thật sự đổi được dấu, sau con trỏ không có chữ, không phải ô mật khẩu, không có vùng chọn |
| Đổi đoạn vừa gõ | Ctrl+Shift+F6. Hook chỉ đếm số ký tự, không giữ chữ. DLL đọc đúng số đó trong chương trình rồi thay |
| Nhớ chế độ | Registry `Software\PkLong\UniKeyGame\Modes`: tên chương trình và 0 hoặc 1. Có ô tắt trong bảng cài đặt |

Chỗ dễ sai nhất: chữ mà chương trình đưa cho TSF có thể đến trễ, hoặc không phải chữ trên màn hình (cửa sổ dòng lệnh trong VS Code). Vì vậy DLL so chữ đọc được với phím vừa bấm: vừa gõ dấu cách mà trước con trỏ vẫn là chữ, hoặc vừa xoá mà chữ không đổi, thì không sửa từ cũ.

Đã thử tự động với TSF thật trong ô RichEdit. Người dùng gõ thử và báo ổn (24/12/2026), không ghi lại từng chương trình đã thử.

## Giai đoạn 4: chỉ làm khi cần

Người dùng chọn ngày 24/12/2026:

| Việc | Quyết định |
|---|---|
| Bộ cài đặt | Làm, vì sẽ chia sẻ cho người khác |
| Chữ ký số | Không. Người tải về sẽ thấy cảnh báo SmartScreen. Dịch vụ ký của Microsoft chỉ nhận cá nhân ở Mỹ và Canada; chứng thư thường khoảng 300–500 USD một năm |
| Khung soạn chat riêng cho game | Không. Không game nào của người dùng cần. Không tìm thấy quy định rõ ràng của Valve và nhà phát hành Truy Kích về loại cửa sổ này |
| DLL 32-bit | Chưa. Lúc kiểm tra, mọi cửa sổ đang mở trên máy đều là 64-bit |

Kết quả ở bản 4.4.0: `build.bat dist` tạo `dist\UniKeyTelex-Setup.exe`, một file khoảng 2 MB.

- Hỏi một lần, xin quyền Administrator một lần, cài vào `Program Files\UniKey Telex`, thêm vào menu Start và danh sách Installed apps.
- Cập nhật được khi bản cũ đang chạy. File đang bị chương trình khác dùng thì đổi tên, xoá sau.
- Gỡ trong Settings. Có ô chọn xoá luôn cài đặt và các từ đã nhớ.
- Mã nguồn nằm sẵn bên trong, vì giấy phép GPL yêu cầu. File kế hoạch này không nằm trong đó.
- `install\` chứa phần dùng chung cho bộ cài và UniKeyGame.

Đã thử tự động trọn vòng cài, cập nhật, gỡ bằng bản thử có thư mục và registry riêng. Bản thử không xin quyền Administrator và không đăng ký DLL với Windows, nên hai bước đó của bộ cài phải thử trên máy thật.

## Giai đoạn 5: giao diện đọc là hiểu

Người dùng chọn ngày 24/12/2026: cửa sổ một trang hai cột, và cả bốn cải tiến dưới đây. Căn cứ là danh sách góp ý công khai của UniKey, OpenKey và EVKey (chỉ đọc tiêu đề).

| Việc ở bản 4.5.0 | Cách làm |
|---|---|
| Cửa sổ mới, có đủ phím tắt | Vẫn là các nút của Windows, có tên, nên dùng được bằng bàn phím và trình đọc màn hình. Chỉ phần vẽ là của mình (`app/src/draw.rs`, `panel.rs`) |
| Phím tắt trong menu chuột phải | |
| V / E cạnh con trỏ khi chuyển bằng phím | `mark.rs`. Chương trình không cho biết vị trí con trỏ thì hiện ở phần dưới cửa sổ. Không hiện trong game |
| Sáng / tối theo Windows, và màu tương phản cao | |
| Nói lý do không gõ được | `status.rs`: bộ gõ khác, quyền Administrator, game, thiếu TSF, bàn phím khác, chưa nhận TSF |
| Ô gõ thử và bảng phím Telex | Ô RichEdit, vì ô nhập thường không cho đọc chữ quanh con trỏ nên hai phím sửa dấu không chạy |

Có test đo mọi dòng chữ ở cỡ 100, 125, 150, 200% để không bị cắt, và test độ tương phản màu chữ.

Bản 4.6.0: danh sách chương trình đã nhớ chế độ Việt / Anh, xem và sửa ngay trong cửa sổ đó (thay chỗ hai cột, có nút quay lại). Đổi được bằng chuột và bằng bàn phím. Đổi chương trình vừa dùng thì có hiệu lực ngay, các chương trình khác thì khi quay lại chúng.

Bản 4.7.0: mỗi màn hình một cỡ chữ (Per-Monitor V2, cần Windows 10 1703; bản cũ hơn chạy như trước). Cửa sổ, ô V / E, biểu tượng ở góc màn hình đều vẽ lại theo màn hình đang đứng. Vị trí con trỏ của chương trình bị Windows phóng to được đổi ra toạ độ thật. Màn hình bị rút ra thì cửa sổ mở lại ở màn hình chính.

Đã thử bằng thông báo WM_DPICHANGED và màn hình giả lập 150%. Máy phát triển chỉ có một màn hình 100%, nên chưa thử: kéo giữa hai màn hình thật, và vị trí ô V / E trong chương trình bị Windows phóng to.

Bản 4.8.0: biểu tượng mới ở mọi chỗ, không còn dùng biểu tượng của UniKey gốc. Mẫu tạo bằng gflow, người dùng chọn mẫu A1, rồi vẽ lại bằng nét vector (`Canvas::mode` trong `app/src/draw.rs`): V đỏ có dấu sắc vàng, E xanh. Các tập tin `.ico` cũng do hàm đó vẽ ra, và có test so hai bên. Sửa hình thì chạy `cargo test -p unikey` với `UNIKEY_ICONS=1` để ghi lại `.ico`.

Bản 4.9.0: sửa lỗi gõ, tìm bằng một bộ mô phỏng bàn phím (đã xoá theo yêu cầu, các ca lỗi chính nằm trong test của `engine`, `core`, `dll`).

- Sửa chữ bằng Backspace rồi gõ tiếp: `nguwo`, lỡ một phím, xoá, `wif` ra "người". Nhấn đúp phím dấu, xoá, bỏ dấu lại thì có dấu.
- TSF biết ký tự trước từ: `100w`, `a[1]`, và `[0]` sau khi bấm chuột vào cuối `arr`. Nhiều chương trình chỉ gọi `OnTestKeyDown` với phím không được nhận, nên phải ghi nhớ ở cả hai bước.
- Gõ nối vào từ có sẵn: `q|` + `uaf` ra "quà". Phím số bên phải giống nhau ở cả hai kiểu gõ.
- Thêm từ tiếng Anh có chữ đôi (passcode, offload, errorCode), isn't, won't; thêm âm tiết thật (huơ, Brâu, Hrê, Mnông).
- Ctrl+Shift+bấm chuột không đổi chế độ. Trong khung chat game chỉ giữ W, A, S, D mới là di chuyển.

Còn lệch giữa hai kiểu gõ: xoá dấu câu rồi gõ tiếp vào từ có chữ số ở đầu.

Chưa làm: màu tối cho menu chuột phải (Windows không có cách chính thức).

## Không nên làm

VNI, VIQR, bảng mã khác, gõ tắt, giao diện nhiều kiểu, đoán từ bằng AI, đồng bộ qua mạng. Chúng làm chương trình nặng, rối, hoặc gửi chữ người dùng gõ ra ngoài.
