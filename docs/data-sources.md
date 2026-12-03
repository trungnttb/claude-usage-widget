# Ba nguồn dữ liệu

App không gọi mạng. Mọi số đều lấy từ máy của người dùng, qua ba đường: hai cho
Claude Code (Nguồn 1, 2) và một cho Codex (Nguồn 3).

Số đo Claude ban đầu ghi ngày 2026-09-10; số đo Codex và lần kiểm lại Claude
ghi ngày 2026-12-03. Bảng giá là cấu hình trong code, không phải số đo hay xác
nhận giá hiện hành. Cách đo và giới hạn ghi kèm từng mục.

---

## Nguồn 1 — transcript JSONL của Claude

`~/.claude/projects/<project-slug>/<session-id>.jsonl`

Chỉ đọc khi Claude được chọn hiện trong widget hoặc trên khay.

Mỗi dòng là một bản ghi JSON. Dòng nào có `message.usage` thì đếm được.

### Trường dùng tới

| Trường | Dùng để |
|---|---|
| `message.usage.input_tokens` | token input thật (không tính cache) |
| `message.usage.output_tokens` | token output |
| `message.usage.cache_read_input_tokens` | token đọc lại từ cache |
| `message.usage.cache_creation.ephemeral_5m_input_tokens` | ghi cache TTL 5 phút |
| `message.usage.cache_creation.ephemeral_1h_input_tokens` | ghi cache TTL 1 giờ |
| `message.usage.speed` | `standard` hoặc `fast`, đổi bảng giá |
| `message.model` | định danh model |
| `message.id` + `requestId` | khóa khử trùng lặp |
| `timestamp` | gom theo ngày, theo cửa sổ |
| `cwd` | gom theo project |
| `sessionId` | gom theo phiên |

Không đọc `message.content`. Đó là nội dung hội thoại, app không cần.

### Khử trùng lặp là bắt buộc

Một API response ghi ra **nhiều dòng JSONL cùng mang một khối `usage`** — mỗi
content block một dòng (thinking, tool_use...), nhưng khối `usage` bị lặp
nguyên vẹn ở tất cả các dòng đó.

Đo trên 126 file:

```
giữ lại   = 5539 bản ghi
bỏ đi     = 5286 bản trùng  (48.8% số dòng có usage)
```

Không khử thì mọi con số bị gấp khoảng đôi. Khóa: `message.id` + `":"` + `requestId`.

### Hiệu năng

Đo bằng bản Rust thật (`cargo test --release -- --ignored real_directory`):

```
126 file · 5539 bản ghi sau khử trùng lặp · 5286 bản trùng bị bỏ
quét toàn bộ: 207 ms
```

**Cẩn thận với `opt-level` trong `Cargo.toml`.** Ban đầu để `opt-level = "s"`
cho bản cài nhỏ, quét mất **1386 ms**. Đổi sang `opt-level = 3` còn **207 ms**,
nhanh gấp 6.5 lần. Lúc khởi động parse toàn bộ; các chu kỳ sau chỉ parse phần
mới ghi thêm, nên không đánh đổi tốc độ lấy vài trăm KB. Binary bản release: 7.9 MB.

Lần đầu mở app quét toàn bộ. Sau đó nhớ `(đường dẫn, kích thước, offset)` từng
file, chỉ đọc phần mới ghi thêm. Dòng cuối có thể bị cắt giữa chừng khi Claude
Code đang ghi — giữ lại phần dư, ghép với lần đọc sau.

Đo lại ngày 2026-12-03 trên 7997 file: quét toàn bộ mất 3.72 giây trước E10,
3.87 giây sau E10, không đạt tiêu chí dưới 1 giây. Chưa xác định nguyên nhân;
theo dõi ở CUW-098. Số 207 ms ở trên chỉ áp cho tập dữ liệu 126 file cũ.

### Quy đổi tiền

Bảng giá USD trên 1 triệu token đang có trong `pricing.rs` (bản chốt 2026-06-24):

| Model | input | output |
|---|---|---|
| `claude-fable-5-1`, `claude-fable-5`, `claude-mythos-5-1`, `claude-mythos-5` | 10 | 50 |
| `claude-opus-5`, `claude-opus-4-8`, `claude-opus-4-7`, `claude-opus-4-6`, `claude-opus-4-5` | 5 | 25 |
| `claude-sonnet-5` | 2 | 10 |
| `claude-sonnet-4-6`, `claude-sonnet-4-5` | 3 | 15 |
| `claude-haiku-4-5` | 1 | 5 |

Hệ số cache, nhân với giá input của chính model đó:

| Loại | Hệ số |
|---|---|
| đọc cache | 0.1 (riêng `claude-fable-5-1`: 0.025) |
| ghi cache TTL 5 phút | 1.25 |
| ghi cache TTL 1 giờ | 2.0 |

Fast mode (`speed: "fast"`, chỉ Opus 5 và Opus 4.8) tính giá 10 / 50.

Định danh model trong transcript có phần đuôi mà bảng giá không có:
`claude-opus-5[1m]`, `claude-haiku-4-5-20251001`. Phải cắt `[...]` và đuôi ngày
trước khi tra bảng. Gặp model lạ thì tính theo mức Opus và **đánh dấu là ước
lượng** trên giao diện, không im lặng bỏ qua.

Kiểm ngày 2026-12-03: cả 6722 bản ghi trên máy dev dùng giá dự phòng vì model
không có trong bảng. Chưa đo lại trên dữ liệu thật để kết luận mức bao phủ hiện tại; xem
CUW-097. Không coi bảng này là xác nhận giá hiện hành của nhà cung cấp.

### Tỉ trọng cache

Đo trên toàn bộ lịch sử, riêng `claude-opus-5`:

```
input thật    8 639 token
đọc cache   857 403 432 token
ghi cache    17 266 653 token
```

Đọc cache chiếm khoảng 99% lượng input. Gộp chung input với cache read thì con
số sai vài bậc. Đây cũng là lý do có thẻ "cache hit rate" trên giao diện: tỉ lệ
này tụt là dấu hiệu có gì đó đang phá cache và làm tốn tiền vô ích.

Tổng toàn bộ lịch sử nếu tính theo giá API: **$1043.92**.

---

## Nguồn 2 — `claude -p "/usage"` (bật mặc định, tắt được)

Đây là đường duy nhất lấy được **phần trăm hạn mức Claude thật từ server**. Transcript
Claude local không chứa thông tin này; Codex có khối hạn mức riêng trong JSONL.

```bash
claude -p "/usage" --output-format json
```

Trả về JSON, phần cần nằm ở `.result` dưới dạng văn bản thuần:

```
You are currently using your subscription to power your Claude Code usage

Current session: 41% used · resets Sep 10, 2:40pm (Asia/Ho_Chi_Minh)
Current week (all models): 23% used · resets Sep 15, 4am (Asia/Ho_Chi_Minh)
Current week (Fable): 22% used · resets Sep 15, 4am (Asia/Ho_Chi_Minh)
```

### Không tốn token

Đo từ chính JSON trả về:

```
total_cost_usd   0
num_turns        0
duration_api_ms  0
usage.*          tất cả bằng 0
```

Lệnh này không gọi model. Chỉ tốn thời gian khởi động CLI.

### Chi phí thời gian

~2.9 giây mỗi lần chạy, gần như toàn bộ là khởi động CLI chứ không phải chờ
mạng. Vì vậy nhịp mặc định là **3 phút**, không phải vài giây.

### Ba dòng cần bắt

| Dòng | Ý nghĩa |
|---|---|
| `Current session: N% used · resets <thời điểm>` | cửa sổ 5 tiếng đang chạy |
| `Current week (all models): N% used · resets <thời điểm>` | hạn mức tuần chung |
| `Current week (<Tên model>): N% used · resets <thời điểm>` | hạn mức tuần riêng của một model |

Dòng thứ ba có tên model thay đổi (`Fable`, có thể là tên khác) nên phải bắt
bằng nhóm chữ tự do, không hard-code `Fable`.

### Điểm dễ vỡ

App phụ thuộc vào câu chữ tiếng Anh trong output. Anthropic sửa câu là parser
hỏng. Cách chống:

1. Parser trả `None` cho từng dòng không khớp, không làm hỏng cả app.
2. Khi cả ba dòng đều không khớp: giao diện hiện trạng thái "không đọc được
   `/usage`", vẫn chạy tiếp bằng số local, không hiện số cũ như thể còn mới.
3. Giữ lần đọc thành công gần nhất kèm thời điểm, hiện kèm ghi chú "số lúc HH:MM".

### Định dạng ngày giờ reset

Output thật trên macOS ngày 2026-12-03 dùng `Dec 3 at 2:40pm (Asia/Saigon)`,
khác fixture cũ `Sep 10, 2:40pm (Asia/Ho_Chi_Minh)`. Dữ liệu có thời gian reset;
parser cũ mất mốc này vì chỉ tách theo dấu phẩy. Fixture đã thay số usage và giờ bằng dữ liệu giả, giữ định dạng thực tế,
lưu riêng trong `src-tauri/tests/fixtures/usage-reset-macos.txt`.

`usage_reset.rs` nhận các nhóm sau, không dựa vào định dạng ngày của hệ điều hành:

- Dấu phẩy hoặc `at`; giờ 12/24 giờ, AM/PM viết hoa/thường, khoảng trắng Unicode.
- Tên tháng tiếng Anh ngắn/dài, ngày trước hoặc sau tháng, có/không có năm;
  tiền tố thứ trong tuần; ngày ISO `YYYY-MM-DD`.
- RFC 3339 có offset, RFC 2822, giờ đơn lẻ, `today`, `tomorrow`, tên thứ.
- Khoảng tương đối như `in 2h30m`, `in 2 hours 30 minutes`.
- Múi giờ IANA (gồm alias `Asia/Saigon`), UTC/GMT và offset `+07:00`.
  Dùng `chrono-tz` với dữ liệu đi kèm ứng dụng; không gọi mạng. Không có múi giờ
  thì mới dùng giờ máy. Giờ đơn lẻ đã qua trong ngày được hiểu là ngày kế tiếp.

Không thể hứa parse mọi văn bản của phiên bản CLI tương lai. Ngày số mơ hồ như
`03/04/2026`, múi giờ không biết, giờ DST lặp/không tồn tại và ngày không hợp lệ
không được đoán. Khi đó `resetsAt` bằng 0, `resetUnparsed` giữ nguyên lời nguồn:
widget hiện nguyên lời đó sau chữ “Reset:”, không tạo đếm ngược hoặc dự đoán giả.
Nếu cả báo cáo không có dòng hạn mức nào khớp (`report-changed`), widget hiện
nguyên văn báo cáo `/usage` dưới thông báo lỗi. Nếu nguồn không có thời gian reset thì hiện “Chưa có thời gian reset”.

### Lệnh này chạy trong shell nào

Trên Git Bash, chuỗi `/usage` bị MSYS2 đổi thành đường dẫn Windows trước khi tới
CLI. App sinh tiến trình trực tiếp (không qua shell) nên không dính. Nhưng khi
kiểm bằng tay thì phải dùng PowerShell, hoặc đặt `MSYS_NO_PATHCONV=1`.

### App tìm file `claude` ở đâu

Không tra PATH thừa hưởng là xong. App đóng gói trên macOS do launchd mở nên
nhận PATH của launchd, trong đó không có chỗ nào mà installer của Claude Code
ghi vào — `claude` chạy tốt trong terminal mà app vẫn báo không tìm thấy.

App tìm theo bốn lớp, dừng ở lớp đầu tiên có kết quả: ô `claudePath` trong cấu
hình → PATH thừa hưởng → các chỗ cài thông dụng → hỏi login shell (tối đa 5
giây). Lý do và ràng buộc: ADR 0004.

Người dùng gặp lỗi `command-not-found` thì chạy `which claude` trong terminal,
dán đường dẫn vào ô "Đường dẫn tới lệnh `claude`" ở cửa sổ cấu hình.

### Lệnh chạy trong thư mục nào

Trong `<thư mục cấu hình>/usage-cwd`, một thư mục rỗng của riêng app.

Không để nó thừa hưởng cwd của app: app đóng gói mở từ Finder có cwd là `/`, mà
CLI coi cwd là project đang mở, nên từ `/` nó đọc vào mọi thư mục được macOS bảo
vệ trong home — người dùng bị hỏi xin quyền `Desktop`, `Music`, `Documents`
từng cái một, dưới tên app.

Kèm theo, cần biết: mỗi lần poll CLI ghi một session file khoảng 2.4 KB vào
`~/.claude/projects/<slug của cwd>/`. Không có `usage` block nên không làm sai
số tiền, nhưng chúng dồn lại đúng trong thư mục mà scanner đang duyệt.

---

## Nguồn 3 — file phiên làm việc của Codex (`rollout-*.jsonl`)

App chỉ đọc nguồn này khi Codex được chọn hiện ở widget hoặc trên khay.

`$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<thời điểm>-<thread id>.jsonl`, mặc định
`CODEX_HOME` là `~/.codex`.

Mọi con số dưới đây đo trên máy dev ngày 2026-12-03, `codex-cli 0.172.0`, 169 file,
99 MB. Chỉ đọc các trường liệt kê trong bảng, không mở nội dung hội thoại.

### Mỗi file là một thread

Dòng đầu của cả 169 file đều là `session_meta`, trong đó có `id` của thread và
`cwd`. Dòng `turn_context` mang `model` của lượt đó. Sau mỗi lần model trả lời,
Codex ghi thêm một dòng `event_msg` loại `token_count`:

| Trường | Dùng để |
|---|---|
| `info.total_token_usage.total_tokens` | tổng token của cả thread tính tới lúc đó, dùng làm khóa khử trùng lặp |
| `info.last_token_usage.*` | token của riêng lần trả lời đó, là số được cộng |
| `rate_limits.primary`, `rate_limits.secondary` | phần trăm hạn mức, độ dài cửa sổ, thời điểm reset |
| `session_meta.payload.id`, `.cwd` | gom theo thread, theo project |
| `turn_context.payload.model` | gom theo model |
| `timestamp` | gom theo ngày |

Không đọc dòng `response_item` (nội dung hội thoại), và không bao giờ mở
`~/.codex/auth.json` nằm cùng thư mục — xem ADR 0005.

### Codex ghi số token khác Claude ở đâu

- `input_tokens` **đã gồm** `cached_input_tokens`. Ví dụ đo được: input 147 493,
  trong đó 113 536 là cache. Muốn ra phần input không qua cache thì phải trừ đi.
  Cộng thẳng như cách làm với Claude thì phần cache bị đếm hai lần.
- `output_tokens` đã gồm `reasoning_output_tokens`. Trong mọi event có đủ số,
  input + output bằng đúng `total_tokens` (147 493 + 558 = 148 051).
- `cache_write_input_tokens` có mặt ở cả 1159 event nhưng chưa lần nào khác 0.
  App giả định nó cũng nằm trong `input_tokens`; giả định này chưa kiểm được.
- 19 event chỉ có `total_tokens`, các trường còn lại đều bằng 0 (tổng 471 414
  token, 0.55%). Chưa rõ vì sao Codex ghi như vậy. App tính chúng là input
  không qua cache, để tổng vẫn khớp.

### Đếm token Codex không trùng, không sót

| Đo | Kết quả |
|---|---|
| Event `token_count` có `info` | 1159 |
| Event lặp lại đúng tổng của event ngay trước | 20 |
| Cộng `last_token_usage` của các event có tổng thay đổi, so với tổng cuối file | khớp 167/167 file |
| Cộng `token_usage_record` (chỉ 25/169 file có), so với cách trên | khớp 24/25 file |
| Event trùng `(timestamp, tổng)` giữa hai file khác nhau | 4, cả 4 đều có tổng bằng 0 |
| Thread con (`parent_thread_id`) chép lại tổng của thread cha | không, 6/6 file kiểm có event đầu tổng bằng số của chính nó |

Vì vậy app đếm theo `token_count`. Khóa khử trùng lặp là `id thread : tổng`: tổng
chỉ tăng trong một thread nên cặp này chỉ đúng một lần trả lời. Một file bị ghi
đè ngắn hơn rồi đọc lại từ đầu cũng không bị đếm hai lần.

Kết quả bản Rust trên toàn bộ thư mục (`cargo test --release -- --ignored
real_codex_directory --nocapture`):

```
files=170 records=1038 malformed=0 tokens=85090378 elapsed=117ms
```

85 090 378 bằng đúng tổng `total_token_usage` cuối của từng file, cộng bằng `jq`
độc lập với parser.

### Hạn mức

Hạn mức Codex nằm sẵn trong file, không phải chạy lệnh nào. Cửa sổ gặp được:

| `primary` | `secondary` | Số event |
|---|---|---|
| 300 phút | 10080 phút | 533 |
| 10080 phút | không có | 505 |

Cửa sổ tuần có lúc nằm ở `primary`, nên app xếp theo độ dài cửa sổ chứ không
theo vị trí: tối đa một ngày là cửa sổ phiên, dài hơn là cửa sổ tuần. Khối
`limit_id: "premium"` không có cửa sổ hạn mức nào, app bỏ qua khối đó để nó
không ghi đè số phần trăm thật đã đọc trước đó.

Hai giới hạn cần biết:

- Số chỉ mới bằng lần chạy Codex gần nhất **trên máy này**. Dùng Codex ở máy khác
  thì số ở đây thấp hơn thực tế cho tới khi Codex chạy lại ở đây. Bản đọc cũ hơn
  15 phút được ghi chú "số liệu từ lần Codex chạy gần nhất, lúc HH:MM".
- Qua thời điểm `resets_at` mà Codex chưa chạy lại thì cửa sổ đó hiện 0% và không
  có đếm ngược, vì app không biết lần reset kế tiếp.

### Không có giá

Model gặp trong dữ liệu: `gpt-5.6-sol`, `gpt-6-astra`, `gpt-6-luna`,
`codex-auto-review`. App không có bảng giá cho chúng và người dùng dùng gói
subscription, nên mọi chỗ của Codex hiện token, không quy ra tiền.

---

## Cái không lấy được

| Muốn | Vì sao không |
|---|---|
| Usage của thiết bị khác, hoặc của claude.ai | Chi tiết token/tiền chỉ lấy từ transcript trên máy này; phần trăm hạn mức là số server trả về, không phải tổng token local |
| Số tiền Anthropic thật sự trừ | Không có với tài khoản subscription. Số app hiện là "nếu tính theo giá API", không phải tiền bị trừ |
| Usage & Cost Admin API | Cần admin key và **không dùng được cho tài khoản cá nhân**. Đã bỏ khỏi phạm vi, xem ADR 0002 |
| Đọc token trong `.credentials.json` để gọi endpoint nội bộ | Cấm, xem ADR 0003 |
| Hạn mức Codex mới hơn lần chạy gần nhất trên máy | Chỉ server biết; lấy được thì phải dùng token trong `~/.codex/auth.json` và gọi mạng, cả hai đều cấm (ADR 0005) |
| Số tiền của Codex | Chưa có bảng giá cho model Codex; app hiện token |
