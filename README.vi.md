# AI Usage Widget

> **Repo này đã chuyển sang [hoha-dev/ai-usage-widget](https://github.com/hoha-dev/ai-usage-widget).**
> Các bản từ v0.2.0 trở đi chỉ phát hành ở đó; repo này chỉ còn để đọc.

Tài liệu chính: [README.md](README.md).

Widget nổi và icon khay hệ thống hiển thị song song mức dùng **Claude Code** và
**Codex**: mỗi bên còn bao nhiêu phần trăm hạn mức, đã dùng bao nhiêu token, và
riêng Claude thì số token đó quy ra bao nhiêu tiền theo giá API. Mỗi provider
một cột trong widget và một số riêng trên khay / menu bar (`CC 41  CX 22`, tiền
tố đổi được). Provider nào hiện ở đâu do bạn chọn trong cấu hình.

Tên cũ là *Claude Usage Widget*. Lần đầu chạy, bản mới copy cấu hình cũ sang và
gỡ login item tên "Claude Usage"; xem [ADR 0005](docs/decisions/0005-nhieu-provider.md).

Chạy trên Windows và macOS. Không gọi mạng, mọi số đọc từ máy của bạn.

Trên macOS, app ẩn khỏi Dock và chạy như tiện ích menu bar. Usage của từng
provider nằm trong widget và menu bar; hiện widget, mở cấu hình hoặc thoát qua menu bar. Windows vẫn có chỉ báo taskbar.

## Nó hiện gì

Ví dụ một cột Claude Code (Codex hiện token thay cho tiền):

```
┌──────────────────────────────────┐
│  Phiên 5 giờ      41%            │
│  ████████░░░░░░░░  còn 1h52m     │
│  theo nhịp hiện tại: 68% khi reset   │
├──────────────────────────────────┤
│  Tuần · mọi model     23%  ███░░░░   │
│  Tuần · Fable     22%  ███░░░░   │
├──────────────────────────────────┤
│  Hôm nay      $85.31             │
│  gấp 1.4 lần trung bình 7 ngày   │
│  ▁▂▅▃█▂▁▄▆▃▂▅█▃                  │
└──────────────────────────────────┘
```

Dòng hữu ích nhất là dòng thứ ba: nó không nói bạn đang ở đâu mà nói bạn sắp
gặp gì. Nếu nhịp dùng hiện tại sẽ làm cạn hạn mức trước lúc reset, nó ghi thẳng
thời điểm cạn.

## Số tiền nghĩa là gì

Là **số tiền nếu lưu lượng đó bị tính theo giá API**, không phải tiền bị trừ
khỏi tài khoản. Với gói subscription thì thứ bị tiêu là hạn mức chứ không phải
tiền, nên hai con số này khác nhau. App hiện cả hai và ghi rõ cái nào là cái nào.

## Lấy dữ liệu từ đâu

Ba nguồn, đều nằm sẵn trên máy:

| Nguồn | Cho gì | Nhịp đọc |
|---|---|---|
| `~/.claude/projects/**/*.jsonl` | token Claude, tiền quy đổi, chia theo project và model | 3 giây |
| `claude -p "/usage"` | phần trăm hạn mức phiên và tuần của Claude | 3 phút |
| `~/.codex/sessions/**/rollout-*.jsonl` | token và phần trăm hạn mức Codex, tính tới lần chạy Codex gần nhất trên máy này | 3 giây |

App không có bảng giá cho Codex nên mọi số của Codex là token.

Lệnh `/usage` không gọi model nên không tốn token — đo được `total_cost_usd: 0`
và `num_turns: 0` trong chính JSON nó trả về.

App **không** đọc `~/.claude/.credentials.json` hay `~/.codex/auth.json`, và
**không** gửi gì ra ngoài.
Lý do trong [ADR 0003](docs/decisions/0003-khong-doc-credentials.md).

App tự tìm file `claude`, không dựa vào `PATH` thừa hưởng — app mở từ Finder
trên macOS không nhận `PATH` của terminal. Nếu vẫn báo không tìm thấy thì chạy
`which claude` rồi dán đường dẫn vào ô **Đường dẫn tới lệnh `claude`** trong cửa
sổ cấu hình. Lý do và bốn lớp tìm kiếm: [ADR 0004](docs/decisions/0004-tim-lenh-claude.md).

## Cài để phát triển

Cần Rust toolchain:

```bash
winget install Rustlang.Rustup                                      # Windows
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh      # macOS
```

Windows 11 đã có sẵn WebView2 nên không cần cài thêm. macOS dùng WKWebView của
hệ thống, cũng không cần cài, nhưng cần Xcode Command Line Tools cho linker:

```bash
xcode-select --install     # bỏ qua nếu đã có
```

Sau đó:

```bash
npm install
npm run tauri dev
```

Đóng gói: `npm run tauri build`. Chạy trên macOS ra `.dmg`, chạy trên Windows ra
installer NSIS. Không cross-compile được, và target không thuộc nền tảng đang
chạy bị bỏ qua **không báo lỗi**.

## Build khi proxy chặn GitHub

Trên Windows, `npm run tauri build` cần tải bộ NSIS về để đóng gói installer. Sau proxy chặn
`github.com` thì bước này hỏng với `CONNECT proxy failed: 407`, dù bản thân
`cargo` và `npm` vẫn chạy được.

Cách chữa: lấy hai file bằng đường khác rồi đặt sẵn vào chỗ Tauri tìm, nó sẽ
bỏ qua bước tải.

| File | Lấy ở đâu | SHA1 |
|---|---|---|
| `nsis-3.11.zip` | `github.com/tauri-apps/binary-releases/releases/download/nsis-3.11/` | `EF7FF767E5CBD9EDD22ADD3A32C9B8F4500BB10D` |
| `nsis_tauri_utils.dll` | `github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.5.3/` | `75197FEE3C6A814FE035788D1C34EAD39349B860` |

```bash
D="$LOCALAPPDATA/tauri/NSIS"
mkdir -p "$D" && unzip -q nsis-3.11.zip -d /tmp/nx && cp -r /tmp/nx/nsis-3.11/. "$D/"
mkdir -p "$D/Plugins/x86-unicode" && cp nsis_tauri_utils.dll "$D/Plugins/x86-unicode/"
```

Tauri kiểm đúng 13 đường dẫn dưới đây; **thiếu một cái là nó xoá cả thư mục rồi
tải lại từ đầu**, nên phải đủ hết trước khi chạy build:

```
makensis.exe                    Include/MUI2.nsh
Bin/makensis.exe                Include/FileFunc.nsh
Stubs/lzma-x86-unicode          Include/x64.nsh
Stubs/lzma_solid-x86-unicode    Include/nsDialogs.nsh
Plugins/x86-unicode/            Include/WinMessages.nsh
  nsis_tauri_utils.dll          Include/Win/COM.nsh
                                Include/Win/Propkey.nsh
                                Include/Win/RestartManager.nsh
```

Phiên bản phải khớp: Tauri CLI hiện tại đòi NSIS 3.11 và plugin v0.5.3, bản khác
sẽ bị từ chối theo SHA1.

## Kiểm tra trước khi commit

```bash
cargo check --manifest-path src-tauri/Cargo.toml
cargo fmt   --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test  --manifest-path src-tauri/Cargo.toml
```

## Tài liệu

| File | Nội dung |
|---|---|
| [docs/backlog.md](docs/backlog.md) | hàng đợi công việc, 45 mục, có tiêu chí nghiệm thu |
| [docs/data-sources.md](docs/data-sources.md) | ba nguồn dữ liệu kèm số đo thật |
| [docs/architecture.md](docs/architecture.md) | kiến trúc và luồng dữ liệu |
| [docs/ui-spec.md](docs/ui-spec.md) | bố cục và các mục cấu hình |
| [docs/decisions/](docs/decisions/) | vì sao chọn Tauri, lựa chọn nguồn dữ liệu, vì sao không đụng token |
| [AGENTS.md](AGENTS.md) | quy tắc cho AI agent làm việc trong repo |

## Số đo thật

Số đo lịch sử trên bản release trước khi thêm Codex và đổi tên app; không phải
đo lại bản nhiều provider hiện tại:

| | Windows 11 | macOS 15 ARM |
|---|---|---|
| Bản cài | 2.0 MB (NSIS) | 2.7 MB (`.dmg`) |
| Kích thước binary | 8.8 MB | 6.2 MB (Mach-O arm64) |
| Build lại từ đầu | — | 2 phút 7 giây |
| RAM lúc rảnh | 181 MB private (app 8.5 MB + 6 tiến trình WebView2) | chưa đo |
| Quét 98 MB transcript | 207 ms | chưa đo |
| Một lần chạy `claude -p /usage` | ~2.9 giây, 0 token | ~2.9 giây, 0 token |

Con số RAM cao hơn hẳn dự đoán ban đầu và làm lung lay lý do chọn Tauri — xem
[ADR 0001](docs/decisions/0001-tauri-thay-vi-electron.md), phần bổ sung cuối file.

## Trạng thái

38/45 mục xong. Phần nhiều provider (E10) đã có: nguồn Codex, widget nhiều cột,
mỗi provider một icon khay, đổi tên. Còn chờ người kiểm trên máy thật: icon khay
trên macOS và Windows (CUW-094), và nâng cấp từ bản cũ đang cài (CUW-096). Hai
việc đã đo nhưng chưa sửa: độ bao phủ bảng giá Claude chưa được đo lại
(CUW-097), và quét toàn bộ transcript Claude mất 3.7 giây trên 7997 file
(CUW-098).

Hai mục trước E10 vẫn chờ kiểm thực tế:

- **CUW-052** menu bar chỉ có chữ; đã chốt bỏ icon, không còn chờ asset template.
- **CUW-082** bản cài macOS: kiểm app không xuất hiện trên Dock, mục giấu taskbar
  không xuất hiện trên macOS, và cấu hình nằm trong
  `~/Library/Application Support/ai-usage-widget/`.

Ba lỗi chỉ lộ ra khi thực sự chạy trên macOS, đều đã sửa: không tìm được lệnh
`claude` (CUW-023), số hiện hai lần trên menu bar (CUW-052), và app xin quyền
`Desktop`/`Music` vì tiến trình con thừa hưởng cwd `/` (CUW-024).

Chi tiết trong [docs/backlog.md](docs/backlog.md).

## Giấy phép

[MIT](LICENSE)
