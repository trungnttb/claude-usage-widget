/**
 * Wording for both windows, in both languages.
 *
 * Vietnamese keeps the English keyword where translating it would make it
 * harder to recognise — cache, model, reset, session id — and describes the
 * behaviour plainly everywhere else. No word here should need a second read.
 *
 * Wrapped in a function so only USAGE_STRINGS reaches the page. These are plain
 * scripts, not modules, so anything declared at the top level here would
 * collide with the same name in the script that consumes it.
 */
(() => {
/** Product names: proper nouns, the same in every language. */
const PROVIDER_NAMES = {
  claude: "Claude Code",
  codex: "Codex",
};

const STRINGS = {
  vi: {
    loading: "Đang đọc dữ liệu…",
    nothingToShow: "Chưa có gì để hiện",

    // Cửa sổ hạn mức. Kèm độ dài cửa sổ vì đó là thứ quyết định con số.
    sessionWindow: "Phiên 5 giờ",
    weekAll: "Tuần · mọi model",
    weekModel: (model) => `Tuần · ${model}`,
    remaining: (duration) => `còn ${duration}`,
    resetting: "đang reset",
    resetUnknown: "Chưa có thời gian reset",
    resetUnparsed: (text) => `Reset: ${text} (chưa đọc được định dạng)`,
    projected: (percent) => `theo nhịp hiện tại: ${percent}% khi reset`,
    runsOutAt: (clock) => `hết hạn mức lúc ${clock}`,

    today: "Hôm nay",
    atApiRates: "quy đổi theo giá API",
    tokensToday: "Token hôm nay",
    tokenBreakdown: (input, cacheRead, output) =>
      `${input} input · ${cacheRead} đọc cache · ${output} output`,
    timesAverage: (ratio) => `gấp ${ratio} lần mức trung bình 7 ngày`,
    percentOfAverage: (percent) => `bằng ${percent}% mức trung bình 7 ngày`,

    modelsToday: "Model hôm nay",
    cacheHitRate: "Tỉ lệ đọc từ cache",
    unknownProject: "(không rõ project)",
    currentSession: "Phiên đang mở",
    sessionTokens: (output, cacheRead) =>
      `${output} output · ${cacheRead} đọc cache`,

    limits: "Hạn mức",
    limitsUnavailable: "không đọc được",
    retry: "Đọc lại",
    retrying: "Đang đọc…",
    readAt: (clock) => `đọc lúc ${clock}`,
    asOfLastRun: (name, clock) =>
      `số liệu từ lần ${name} chạy gần nhất, lúc ${clock}`,
    noData: (name) => `Chưa thấy dữ liệu ${name} trên máy này.`,

    errors: {
      "not-logged-in":
        "Chưa đăng nhập Claude Code, hoặc tài khoản không dùng gói subscription. Chạy `claude` trong terminal rồi đăng nhập.",
      "report-changed":
        "Báo cáo /usage không còn dòng hạn mức nào. Có thể Anthropic đã đổi câu chữ.",
      "command-not-found":
        "Không tìm thấy lệnh `claude`. Chạy `which claude` trong terminal rồi dán đường dẫn vào ô đường dẫn ở cửa sổ cấu hình.",
      "timed-out": "Lệnh `claude` không trả lời kịp.",
      "command-failed": "Lệnh `claude` chạy lỗi.",
      "unreadable-output": "Không đọc được kết quả lệnh `claude` trả về.",
    },

    settings: {
      title: "Cấu hình",
      groupDisplay: "Hiển thị",
      groupProviders: "Provider",
      groupSources: "Nguồn dữ liệu",

      widgetProviders: "Hiện trong widget",
      trayProviders: "Hiện trên khay / menu bar",
      trayProvidersHint:
        "Mỗi provider được chọn có một icon riêng, hiện loại số chọn ở mục \"Số hiện ở khay\" bên dưới. Bỏ chọn hết thì khay chỉ còn icon app để mở menu.",
      trayPrefixes: "Tiền tố trước số trên menu bar",
      trayPrefixesHint:
        "Ví dụ CC 41. Xóa trống thì chỉ hiện số. Icon khay trên Windows không có chỗ cho chữ, nên ở đó provider được phân biệt bằng dải màu dưới số.",
      layout: "Xếp các cột provider trong widget",
      layoutColumns: "Cạnh nhau",
      layoutRows: "Trên dưới",
      groupAlerts: "Cảnh báo",
      groupWindow: "Cửa sổ",

      language: "Ngôn ngữ",
      trayMetric: "Số hiện ở khay",
      trayMetricSession: "Phần trăm phiên",
      trayMetricWeek: "Phần trăm tuần",
      trayMetricBoth: "Cả hai, xếp chồng",
      trayMetricCost: "Tiền hôm nay (Codex hiện token)",
      trayMetricTokens: "Token hôm nay",
      currency: "Đơn vị tiền",
      exchangeRate: "Tỉ giá 1 USD",

      usageEnabled: "Đọc hạn mức bằng lệnh `claude -p /usage`",
      usageEnabledHint:
        "Tắt thì chỉ còn phần tiền quy đổi từ transcript. Lệnh này không tốn token.",
      codexSourceHint:
        "Codex: app đọc các file trong ~/.codex/sessions. Hạn mức lấy từ lần chạy Codex gần nhất, không cần chạy lệnh nào. Codex không có bảng giá nên chỉ hiện token.",
      transcriptInterval: "Nhịp đọc transcript (giây)",
      usageInterval: "Nhịp chạy /usage (giây)",
      usageIntervalHint: "Mỗi lần chạy mất khoảng 3 giây khởi động CLI.",
      claudePath: "Đường dẫn tới lệnh `claude`",
      claudePathHint:
        "Để trống thì app tự tìm ở những chỗ cài thông dụng. Chỉ điền khi app báo không tìm thấy: chạy `which claude` trong terminal rồi dán kết quả vào đây.",

      notificationsEnabled: "Báo khi vượt mức",
      sessionAlert: "Mức cảnh báo phiên (%)",
      weekAlert: "Mức cảnh báo tuần (%)",

      alwaysOnTop: "Luôn nằm trên cửa sổ khác",
      skipTaskbar: "Không hiện trên taskbar",
      autostart: "Mở cùng hệ điều hành",
      opacity: "Độ đậm nền",
      saved: "Đã lưu",

      cards: {
        session: "Phần trăm phiên",
        forecast: "Dự đoán hết hạn mức",
        weekAll: "Phần trăm tuần chung",
        weekModel: "Phần trăm tuần theo model",
        costToday: "Tiền hôm nay (Codex: token)",
        chart: "Biểu đồ 14 ngày",
        models: "Tỉ lệ model",
        cacheHitRate: "Tỉ lệ đọc từ cache",
        topProject: "Project tốn nhất",
        currentSession: "Phiên đang mở",
      },
    },
  },

  en: {
    loading: "Reading…",
    nothingToShow: "Nothing to show",

    sessionWindow: "5-hour session",
    weekAll: "Week · all models",
    weekModel: (model) => `Week · ${model}`,
    remaining: (duration) => `${duration} left`,
    resetting: "resetting",
    resetUnknown: "Reset time unavailable",
    resetUnparsed: (text) => `Reset: ${text} (unrecognized format)`,
    projected: (percent) => `at this rate: ${percent}% by reset`,
    runsOutAt: (clock) => `runs out at ${clock}`,

    today: "Today",
    atApiRates: "at API rates",
    tokensToday: "Tokens today",
    tokenBreakdown: (input, cacheRead, output) =>
      `${input} input · ${cacheRead} cache read · ${output} output`,
    timesAverage: (ratio) => `${ratio}× the 7-day average`,
    percentOfAverage: (percent) => `${percent}% of the 7-day average`,

    modelsToday: "Models today",
    cacheHitRate: "Cache hit rate",
    unknownProject: "(unknown project)",
    currentSession: "Current session",
    sessionTokens: (output, cacheRead) =>
      `${output} output · ${cacheRead} cache read`,

    limits: "Limits",
    limitsUnavailable: "unavailable",
    retry: "Retry",
    retrying: "Reading…",
    readAt: (clock) => `read at ${clock}`,
    asOfLastRun: (name, clock) => `as of ${name}'s last run at ${clock}`,
    noData: (name) => `No ${name} data found on this machine yet.`,

    errors: {
      "not-logged-in":
        "Not signed in to Claude Code, or this account has no subscription. Run `claude` in a terminal and sign in.",
      "report-changed":
        "The /usage report no longer contains a limit line. Anthropic may have reworded it.",
      "command-not-found":
        "The `claude` command could not be found. Run `which claude` in a terminal and paste the path into the settings window.",
      "timed-out": "The `claude` command did not answer in time.",
      "command-failed": "The `claude` command failed.",
      "unreadable-output": "Could not read what the `claude` command returned.",
    },

    settings: {
      title: "Settings",
      groupDisplay: "Display",
      groupProviders: "Providers",
      groupSources: "Data sources",

      widgetProviders: "Show in the widget",
      trayProviders: "Show in the tray / menu bar",
      trayProvidersHint:
        "Each selected provider gets its own icon, showing the figure chosen under \"Number in the tray\" below. With none selected, the tray keeps a plain app icon for the menu.",
      trayPrefixes: "Text before the number in the menu bar",
      trayPrefixesHint:
        "For example CC 41. Leave it empty to show the number alone. The Windows tray icon has no room for text, so there the colour strip under the number tells providers apart.",
      layout: "Arrange provider columns in the widget",
      layoutColumns: "Side by side",
      layoutRows: "One above the other",
      groupAlerts: "Alerts",
      groupWindow: "Window",

      language: "Language",
      trayMetric: "Number in the tray",
      trayMetricSession: "Session percentage",
      trayMetricWeek: "Weekly percentage",
      trayMetricBoth: "Both, stacked",
      trayMetricCost: "Today's cost (tokens for Codex)",
      trayMetricTokens: "Today's tokens",
      currency: "Currency",
      exchangeRate: "Rate per USD",

      usageEnabled: "Read limits with `claude -p /usage`",
      usageEnabledHint:
        "Turn off to keep only the cost converted from transcripts. The command spends no tokens.",
      codexSourceHint:
        "Codex: the app reads the files in ~/.codex/sessions. Limits come from the most recent Codex run; no command is run. Codex has no price table, so it shows tokens only.",
      transcriptInterval: "Transcript interval (seconds)",
      usageInterval: "/usage interval (seconds)",
      usageIntervalHint: "Each run costs about 3 seconds of CLI startup.",
      claudePath: "Path to the `claude` command",
      claudePathHint:
        "Left empty, the app searches the usual install locations. Fill it in only when the app reports it cannot find the command: run `which claude` in a terminal and paste the result here.",

      notificationsEnabled: "Notify when a limit is passed",
      sessionAlert: "Session threshold (%)",
      weekAlert: "Weekly threshold (%)",

      alwaysOnTop: "Keep above other windows",
      skipTaskbar: "Hide from the taskbar",
      autostart: "Start with the system",
      opacity: "Background opacity",
      saved: "Saved",

      cards: {
        session: "Session percentage",
        forecast: "Forecast of running out",
        weekAll: "Weekly percentage, all models",
        weekModel: "Weekly percentage per model",
        costToday: "Today's cost (Codex: tokens)",
        chart: "14-day chart",
        models: "Model mix",
        cacheHitRate: "Cache hit rate",
        topProject: "Most expensive project",
        currentSession: "Current session",
      },
    },
  },
};

/** Falls back to Vietnamese for an unknown code rather than rendering blanks. */
function stringsFor(language) {
  return STRINGS[language] ?? STRINGS.vi;
}

/**
 * Clock format follows the language: Vietnamese reads a 24-hour clock, English
 * a 12-hour one. Left explicit rather than taken from the OS locale, which is
 * often English on a machine whose owner wants Vietnamese.
 */
function formatClockFor(language, unixSeconds) {
  const vietnamese = language === "vi";
  return new Date(unixSeconds * 1000).toLocaleTimeString(
    vietnamese ? "vi-VN" : "en-US",
    {
      // A leading zero belongs on a 24-hour clock and looks wrong on a
      // 12-hour one.
      hour: vietnamese ? "2-digit" : "numeric",
      minute: "2-digit",
      hour12: !vietnamese,
    },
  );
}

  window.USAGE_STRINGS = { stringsFor, formatClockFor, PROVIDER_NAMES };
})();
