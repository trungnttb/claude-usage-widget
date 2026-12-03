# Giao diện

## Cửa sổ nổi

Không viền, bo góc, luôn nằm trên, kéo được bằng cách giữ chuột vào nền. Mỗi
provider một cột rộng 260 px, đầu cột ghi tên provider (Claude Code màu cam,
Codex màu xanh dương). Mặc định hai cột đặt cạnh nhau, tức 520 px; chọn "Trên
dưới" thì giữ 260 px và xếp provider này dưới provider kia. Cao co theo số thẻ
đang bật. Nhớ vị trí giữa các lần mở.

Codex không có bảng giá nên thẻ "Hôm nay" của Codex thành "Token hôm nay", kèm
dòng chia input · đọc cache · output. Biểu đồ 14 ngày, tỉ lệ model, project tốn
nhất và phiên đang mở của Codex đều tính theo token.

```
┌──────────────────────────────────┐
│  Phiên 5 giờ      41%            │   ← ví dụ một cột Claude Code
│  ████████░░░░░░░░  còn 1h52m     │
│  theo nhịp hiện tại: 68% khi reset │   ← dự đoán
├──────────────────────────────────┤
│  Tuần · mọi model     23%  ███░░░░   │
│  Tuần · Fable     22%  ███░░░░   │
├──────────────────────────────────┤
│  Hôm nay      $85.31             │
│  gấp 1.4 lần trung bình 7 ngày   │
│  ▁▂▅▃█▂▁▄▆▃▂▅█▃                  │   ← 14 ngày
├──────────────────────────────────┤
│  opus-5   68%   fable-5-1  31%   │
│  cache hit 99.1%                 │
│  jb-e2e  $41.20                  │
└──────────────────────────────────┘
```

Màu theo mức đã dùng: dưới 50% xanh, từ 50% đến dưới 80% vàng, từ 80% đỏ. Áp cho cả thanh
ngang, icon khay, và thanh trên nút taskbar.

Khi có mốc reset hợp lệ, widget đếm ngược mỗi giây. Nếu chưa parse được, vẫn
hiện nguyên văn thời gian nguồn trả về sau chữ “Reset:”. Nguồn không
trả thời gian thì hiện “Chưa có thời gian reset”. Không dự đoán khi thiếu mốc.

## Khay hệ thống và taskbar

Ràng buộc nền tảng đã xác minh, chi tiết trong `AGENTS.md`:

| | Windows | macOS |
|---|---|---|
| Khay / menu bar | `set_title` **không chạy** → vẽ số vào icon 32×32, dải màu provider ở cạnh dưới | `set_title("CC 41")` hiện chữ thẳng, **không icon** |
| Tooltip khi rê chuột | có | có |
| Nút taskbar / Dock | `set_progress_bar` vẽ thanh theo % · `set_overlay_icon` gắn badge | Ẩn hoàn toàn khỏi Dock (`ActivationPolicy::Accessory`) |

Hai cách này loại nhau, không cộng vào nhau. Làm cả hai trên macOS thì con số
hiện hai lần cạnh nhau — một lần theo màu mức, một lần theo màu chữ menu bar.
Nên trên macOS `update()` gọi `set_icon(None)`: chỉ còn con số.

Kéo theo hai điều:

- Giới hạn 3 ký tự là ràng buộc của bitmap 32 pixel, không áp cho text. Áp cho
  text thì `12.3M` bị cắt thành `12.`.
- `set_title` là text trần nên **không mang được màu mức**. Trên macOS màu mức
  chỉ còn ở widget.

**Mỗi provider được chọn có một icon riêng**, mang số của chính nó theo cùng
một kiểu số (phần trăm phiên, tuần, tiền, token). Không gộp số của hai provider
vào một icon. Chọn "Tiền hôm nay" thì icon Codex hiện token, vì Codex không có
giá. Bỏ chọn hết provider thì còn một icon app trơn, để vẫn mở được menu.

- macOS: chữ của mỗi mục là `<tiền tố> <số>`. Tiền tố đặt trong cấu hình, mặc
  định `CC` cho Claude Code và `CX` cho Codex, xóa trống thì chỉ hiện số. Tối đa 8
  ký tự, vì menu bar trên máy có tai thỏ ẩn mất những mục bị đẩy qua phần tai.
- Windows: icon không có chỗ cho chữ. Khi có từ hai provider trở lên, cạnh dưới
  icon có dải màu 3 px (cam cho Claude, xanh dương cho Codex). Khi hai số xếp
  chồng đã chiếm hết chiều cao thì bỏ dải màu chứ không thu nhỏ chữ số; tooltip
  vẫn ghi tên provider.
- Nút taskbar Windows hiện phần trăm phiên cao nhất trong các provider được
  chọn cho khay; nếu không chọn provider nào cho khay thì lấy trong các provider
  đang hiện ở widget. App macOS ẩn khỏi Dock; widget và cấu hình vẫn mở được qua menu bar.
  Menu bar là chỗ mở lại widget, mở cấu hình và thoát ứng dụng.

Nhấn trái vào icon khay: hiện/ẩn cửa sổ nổi. Nhấn phải: menu gồm Hiện widget
(luôn hiện, không đảo trạng thái; trên macOS app không có icon Dock nên đây là
đường mở lại chắc chắn), Mở cấu hình,
Đọc lại ngay (đọc lại transcript của mọi provider, rồi chạy `/usage` nếu đang
bật), Thoát.

## Thẻ bật tắt được

Toàn bộ danh sách, kèm trạng thái mặc định:

| Thẻ | Mặc định | Nguồn |
|---|---|---|
| Phần trăm session + đếm ngược tới reset | bật | Claude: `/usage`; Codex: JSONL |
| Dự đoán cạn hạn mức | bật | tính ra |
| Phần trăm tuần chung | bật | Claude: `/usage`; Codex: JSONL |
| Phần trăm tuần theo model | bật | Claude: `/usage`, khi nguồn có trả về |
| Tiền hôm nay (Codex: token) + so với trung bình 7 ngày | bật | JSONL |
| Biểu đồ cột 14 ngày | bật | JSONL |
| Tỉ lệ model hôm nay | bật | JSONL |
| Cache hit rate | tắt | JSONL |
| Project tốn nhất hôm nay | tắt | JSONL |
| Phiên đang chạy | tắt | JSONL |

## Cửa sổ cấu hình

Rộng 380 px.

**Provider**
- Hiện trong widget: Claude Code, Codex (mặc định cả hai)
- Hiện trên khay / menu bar: Claude Code, Codex (mặc định cả hai)
- Tiền tố trước số trên menu bar, mỗi provider một ô: mặc định `CC`, `CX`
- Xếp các cột provider trong widget: Cạnh nhau (mặc định) / Trên dưới

**Hiển thị**
- Số chính ở khay: `phần trăm session` (mặc định) / `phần trăm tuần` / `cả hai, xếp chồng` /
  `tiền hôm nay` / `token hôm nay`
- Bật tắt từng thẻ trong bảng trên
- Đơn vị tiền: USD, hoặc VND kèm ô nhập tỉ giá

**Nguồn**
- Bật tắt `/usage`. Tắt thì thẻ hạn mức Claude biến mất; hạn mức Codex vẫn đọc từ JSONL
- Đường dẫn tới lệnh `claude`: để trống để app tự tìm
- Nhịp đọc JSONL: mặc định 3 giây
- Nhịp chạy `/usage`: mặc định 3 phút, tối thiểu 60 giây
- Một dòng giải thích nguồn Codex: đọc `~/.codex/sessions`, không chạy lệnh nào

**Cảnh báo**
- Bật tắt thông báo hệ thống
- Mức cảnh báo session: mặc định 80%
- Mức cảnh báo tuần: mặc định 85%
- Chỉ báo một lần mỗi khi vượt mức, không lặp lại tới khi cửa sổ reset

**Cửa sổ**
- Luôn nằm trên: bật
- Độ trong suốt nền: 0–100%
- Giấu khỏi taskbar: tắt trên Windows, không có mục này trên macOS
- Mở cùng hệ điều hành: tắt

## Trạng thái phải hiện rõ

Năm trạng thái dưới đây dễ bị bỏ sót và làm người dùng tin nhầm số:

1. **Chưa đọc được `/usage`** — hiện `hạn mức: không đọc được` kèm nút thử lại,
   không hiện số cũ như thể còn mới.
2. **Số `/usage` đã cũ** — khi lần đọc gần nhất quá hai chu kỳ, hiện thêm
   `đọc lúc HH:MM` bên cạnh.
3. **Hạn mức Codex lấy từ lần chạy trước** — bản đọc cũ hơn 15 phút ghi thêm
   `số liệu từ lần Codex chạy gần nhất, lúc HH:MM`. Không có nút thử lại, vì app không
   tự lấy được số mới hơn mà không gọi mạng.
4. **Máy chưa có dữ liệu của một provider** — cột đó chỉ ghi `Chưa thấy dữ liệu
   <tên> trên máy này.`, không vẽ thẻ rỗng.
5. **Có model ngoài bảng giá** — hiện dấu `~` trước số tiền và giải thích khi rê
   chuột, vì lúc đó tiền là ước lượng theo mức Opus.

## Nguyên tắc chữ nghĩa

Số tiền luôn kèm ngữ cảnh **"quy đổi theo giá API"**, và chỉ Claude có số tiền. Đây không phải tiền bị trừ khỏi
tài khoản subscription. Nhầm chỗ này là nhầm nghiêm trọng nhất mà app có thể gây ra.
