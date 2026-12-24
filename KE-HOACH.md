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

Chạy tất cả: `build.bat test`.

## Gõ thật

- Người dùng đã gõ thử bản Rust và báo ổn (24/12/2026), chưa ghi lại từng chương trình đã thử.
- VS Code: khi gõ bằng TSF, gợi ý lệnh có thể chỉ hiện sau khi gõ xong từ.

## Việc còn lại

1. Sửa lỗi phát hiện được khi dùng hằng ngày.
2. Nếu cần: DLL 32-bit cho chương trình 32-bit, chữ ký số.

---

# Kế hoạch phát triển (24/12/2026)

Giai đoạn 1 và 2 đã được duyệt và làm xong phần mã. Giai đoạn 3 trở đi chờ duyệt.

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

Sửa cùng đợt: TSF đã cài và đang bật nhưng không chương trình nào dùng. UniKey ghi là đã chọn bàn phím TSF cả khi Windows từ chối hoặc bỏ chọn ngay sau đó, rồi không thử lại. Giờ nó kiểm tra lại mỗi lần chuyển chương trình. Chưa xác nhận trên máy thật.

## Giai đoạn 3: những thứ chỉ TSF mới làm được

1. Sửa dấu ở từ đã gõ xong: đưa con trỏ về cuối từ `tiêng`, bấm `s` ra `tiếng`.
2. Quên bật tiếng Việt: bấm một phím để đổi `tieengs vieetj` thành `tiếng việt`, bấm lần nữa để đổi lại.
3. Nhớ chế độ Việt/Anh theo từng chương trình.

Chương trình không cho đọc chữ quanh con trỏ thì mục 1 và 2 không hoạt động ở đó. Phải thử từng chương trình trước khi làm chính thức.

## Giai đoạn 4: chỉ làm khi cần

- Khung soạn chat riêng cho game chặn chữ do bộ gõ gửi vào. Có rủi ro với hệ thống chống gian lận, phải tìm hiểu quy định từng game trước.
- DLL 32-bit, chữ ký số, bộ cài đặt: khi chia sẻ cho người khác dùng.

## Không nên làm

VNI, VIQR, bảng mã khác, gõ tắt, giao diện nhiều kiểu, đoán từ bằng AI, đồng bộ qua mạng. Chúng làm chương trình nặng, rối, hoặc gửi chữ người dùng gõ ra ngoài.
