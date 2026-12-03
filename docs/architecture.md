# Kiến trúc

## Nhìn tổng thể

```text
Nguồn                               Backend Rust                  Giao diện
Claude JSONL ── tail.rs ── transcript.rs ──┐
Claude CLI ────────────── usage_cli.rs ────┼── collector.rs
Codex JSONL ── tail.rs ─── codex.rs ───────┘       │
                                                ▼
settings.rs ───────────────────────────────► Snapshot
(đọc/ghi cấu hình)                         (mỗi provider một mục)
                                                ├── tray.rs: mỗi provider một icon
                                                ├── window.rs: taskbar Windows
                                                └── sự kiện "snapshot" ──► widget
Cửa sổ settings ── IPC ──► cập nhật cấu hình và phát lại snapshot
```

Không framework, không bước build cho frontend. Hai file HTML, CSS thuần, JS
thuần. Lý do: giao diện chỉ hiện vài con số và một biểu đồ cột; thêm React vào
đây làm bản cài to lên mà không đổi được gì cho người dùng.

## Luồng dữ liệu

Backend là nơi duy nhất giữ trạng thái. Frontend không tính tổng usage, giá hay dự đoán; chỉ định dạng và vẽ
struct nhận được, đồng thời cập nhật đếm ngược từ thời điểm reset.

1. Hai vòng lặp chạy độc lập theo nhịp riêng. Vòng transcript đọc file của cả
   Claude lẫn Codex (hạn mức Codex đến cùng các file đó); vòng `/usage` chỉ
   dành cho Claude. Provider không được chọn hiện ở widget hay khay thì không
   được đọc.
2. Mỗi lần một bộ ghi xong, backend dựng lại `Snapshot` và phát sự kiện
   `snapshot` xuống frontend.
3. Frontend nhận `Snapshot`, vẽ lại. Khi mở cửa sổ, frontend lấy snapshot và
   cấu hình qua IPC; thao tác đọc lại gửi yêu cầu cho backend, không tự chạy CLI.

Hệ quả: các nguồn hỏng độc lập. `/usage` không đọc được thì phần trăm Claude
hiện trạng thái không rõ, còn số tiền từ transcript và toàn bộ số Codex vẫn chạy
bình thường.

## `Snapshot` — hợp đồng giữa Rust và giao diện

Đây là thứ duy nhất frontend biết. Mọi thay đổi ở đây phải sửa cả hai phía.

```rust
struct Snapshot {
    providers: Vec<ProviderSnapshot>, // theo thứ tự Claude, Codex
    scanned_at: i64,
}

struct ProviderSnapshot {
    id: ProviderId,                // claude | codex
    name: String,                  // tên sản phẩm, không dịch
    priced: bool,                  // false: mọi số là token, không có tiền
    has_data: bool,                // đã tìm thấy và đọc được thư mục chưa

    limits: Option<Limits>,        // None khi chưa đọc được
    limits_read_at: Option<i64>,   // để hiện "đọc lúc HH:MM"
    limits_stale: bool,            // backend quyết định, frontend chỉ hiện
    limits_error: Option<LimitsError>,
    can_retry: bool,               // Claude chạy lại /usage được, Codex thì không

    today: DayTotals,
    days: Vec<DayTotals>,          // 14 ngày gần nhất, cho biểu đồ cột
    avg_7d: f64,                   // đơn vị đô la nếu priced, ngược lại là token
    today_vs_avg: Option<f64>,

    by_model: Vec<ModelTotals>,    // hôm nay, nặng nhất trước
    by_project: Vec<ProjectTotals>,// hôm nay, theo tiền rồi theo token
    current_session: Option<SessionTotals>,
    cache_hit_rate: f64,           // cache_read / tổng input
    has_estimated_pricing: bool,   // true khi gặp model ngoài bảng giá
}
```

Hạn mức có `resetsAt` là Unix giây và `resetUnparsed` là lời nguồn nếu không
parse được mốc thời gian. `usage_reset.rs` xử lý định dạng CLI và múi giờ,
frontend chỉ đếm ngược hoặc hiển thị lời nguồn bằng text, không parse lại ngày giờ.

## Dự đoán cạn hạn mức

Dự đoán do backend tính từ phần trăm đã dùng và thời điểm reset.

Cách tính, cho cả cửa sổ session lẫn cửa sổ tuần:

```
đã_trôi   = bây_giờ - (thời_điểm_reset - độ_dài_cửa_sổ)
còn_lại   = thời_điểm_reset - bây_giờ
nhịp      = phần_trăm_đã_dùng / đã_trôi
dự_kiến   = phần_trăm_đã_dùng + nhịp * còn_lại
```

- `dự_kiến < 100` → hiện `theo nhịp hiện tại: N% khi reset`
- `dự_kiến >= 100` → giải ra thời điểm chạm 100%, hiện `hết hạn mức lúc HH:MM`

Điều kiện để không hiện số vô nghĩa: bỏ qua khi `đã_trôi` dưới 10 phút (nhịp lúc
đó nhiễu quá mạnh), và khi `phần_trăm_đã_dùng` bằng 0.

Độ dài cửa sổ lấy từ `Window::window_seconds` khi nguồn có ghi (Codex ghi
`window_minutes`). `/usage` của Claude không ghi, nên dùng mặc định: phiên 5
tiếng, tuần 7 ngày. Mốc bắt đầu luôn suy ra từ thời điểm reset, không hard-code.

## Vì sao tách `pricing.rs` riêng

Bảng giá là thứ thay đổi từ bên ngoài, không phụ thuộc phần còn lại của app.
Tách riêng để: sửa giá không đụng logic đọc file, và test được bằng số cụ thể
mà không cần dựng file JSONL giả.

## Chỉ báo hệ điều hành

Mỗi provider có một mục riêng trên khay / menu bar. Windows giữ thanh phần trăm
và overlay trên taskbar theo phiên có phần trăm cao nhất trong các provider
được chọn cho khay (hoặc các provider đang hiện nếu danh sách khay rỗng).
macOS dùng `ActivationPolicy::Accessory` lúc khởi động: app không hiện trên
Dock, vẫn mở được widget và cấu hình qua menu bar. Các lần cập nhật snapshot
không ghi chỉ báo lên Dock. Xem ADR 0005.

## Đọc thêm

- `docs/data-sources.md` — ba nguồn, kèm số đo thật
- `docs/ui-spec.md` — bố cục và các mục cấu hình
- `docs/decisions/` — vì sao chọn như vậy
