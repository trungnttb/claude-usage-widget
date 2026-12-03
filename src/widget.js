const { event, core, window: tauriWindow } = window.__TAURI__;
const { stringsFor, formatClockFor } = window.USAGE_STRINGS;

/** Latest snapshot from the backend. The frontend computes nothing else. */
let snapshot = null;
let settings = null;
/** Wording for the configured language, refreshed whenever settings change. */
let t = stringsFor("vi");

const root = document.getElementById("widget");

// -- formatting ------------------------------------------------------------

/**
 * The largest two units that still carry information: "4 ngày 15h", "1h52m",
 * "12m". Weekly windows run to over a hundred hours, which nobody reads as a
 * length of time, so days take over past a day.
 */
function formatDuration(seconds) {
  if (seconds <= 0) return "0s";
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  // Vietnamese spaces the unit as a word, English abbreviates it.
  const withDays =
    settings.language === "vi" ? `${days} ngày ${hours}h` : `${days}d ${hours}h`;
  if (days > 0) return withDays;
  if (hours > 0) return `${hours}h${String(minutes).padStart(2, "0")}m`;
  if (minutes > 0) return `${minutes}m`;
  return `${seconds}s`;
}

function formatClock(unixSeconds) {
  return formatClockFor(settings.language, unixSeconds);
}

/** Below 50% reads as fine, 80% and over as the point to act. */
function level(percent) {
  if (percent >= 80) return "danger";
  if (percent >= 50) return "warn";
  return "ok";
}

function nowSeconds() {
  return Math.floor(Date.now() / 1000);
}

// -- building blocks -------------------------------------------------------

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function bar(percent) {
  const track = element("div", "bar");
  const fill = element("div", "bar-fill");
  fill.style.width = `${Math.min(percent, 100)}%`;
  fill.dataset.level = level(percent);
  track.append(fill);
  return track;
}

/**
 * One limit window: the percentage, a bar, the countdown, and where the
 * current rate is heading.
 */
function limitCard(label, window_, showForecast) {
  const card = element("section", "card");

  const head = element("div", "row");
  head.append(element("span", "label", label));
  const value = element("span", "value", `${Math.round(window_.percentUsed)}%`);
  value.dataset.level = level(window_.percentUsed);
  head.append(value);
  card.append(head, bar(window_.percentUsed));

  if (window_.resetsAt > 0) {
    // Marked so the one-second tick can rewrite it without a new snapshot.
    const countdown = element("div", "muted countdown");
    countdown.dataset.resetsAt = String(window_.resetsAt);
    card.append(countdown);
  } else {
    card.append(element("div", "muted", window_.resetUnparsed
      ? t.resetUnparsed(window_.resetUnparsed)
      : t.resetUnknown));
  }

  if (showForecast && window_.forecast) {
    card.append(forecastLine(window_.forecast));
  }
  return card;
}

/** The line that says where the current rate lands, not where it stands. */
function forecastLine(forecast) {
  if (forecast.exhaustedAt) {
    const line = element(
      "div",
      "forecast",
      t.runsOutAt(formatClock(forecast.exhaustedAt)),
    );
    line.dataset.level = "danger";
    return line;
  }
  return element(
    "div",
    "forecast",
    t.projected(Math.round(forecast.projectedPercent)),
  );
}

/**
 * Costs are what the traffic would bill at API rates, not what a subscription
 * is charged, so every place one is shown says so. Only providers with a price
 * table have one; the rest are shown in tokens.
 */
function formatMoney(usd) {
  if (settings.currency.code === "VND") {
    const dong = usd * settings.currency.vndRate;
    return `${Math.round(dong).toLocaleString("vi-VN")}₫`;
  }
  return `$${usd.toFixed(2)}`;
}

/**
 * A tilde means at least one record used a model absent from the price table
 * and was billed at the Opus rate as an approximation.
 */
function maybeApproximate(p, text) {
  return p.hasEstimatedPricing ? `~${text}` : text;
}

/** A provider's figure for a day: dollars when it has prices, else tokens. */
function dayValue(p, day) {
  return p.priced ? day.costUsd : day.tokens.total;
}

function formatDayValue(p, day) {
  return p.priced ? formatMoney(day.costUsd) : formatTokens(day.tokens.total);
}

/** Today's spend or tokens, and whether that is unusual for this user. */
function todayCard(p) {
  const card = element("section", "card");

  const head = element("div", "row");
  head.append(element("span", "label", p.priced ? t.today : t.tokensToday));
  head.append(
    element(
      "span",
      "value",
      p.priced
        ? maybeApproximate(p, formatMoney(p.today.costUsd))
        : formatTokens(p.today.tokens.total),
    ),
  );
  card.append(head);
  if (p.priced) {
    card.append(element("div", "muted", t.atApiRates));
  } else {
    const tokens = p.today.tokens;
    card.append(
      element(
        "div",
        "muted",
        t.tokenBreakdown(
          formatTokens(tokens.input),
          formatTokens(tokens.cacheRead),
          formatTokens(tokens.output),
        ),
      ),
    );
  }

  const ratio = p.todayVsAvg;
  if (ratio !== null && ratio !== undefined) {
    // A bare figure says nothing without the user's own baseline: their days
    // range from a few dollars to over a hundred.
    const wording =
      ratio >= 1
        ? t.timesAverage(ratio.toFixed(1))
        : t.percentOfAverage(Math.round(ratio * 100));
    const line = element("div", "muted", wording);
    if (ratio >= 2) line.dataset.level = "warn";
    card.append(line);
  }

  if (settings.cards.chart) card.append(chart(p));
  return card;
}

/**
 * Fourteen days as bars. Drawn with plain elements rather than a charting
 * library, which for fourteen values would cost more than it gives.
 */
function chart(p) {
  const peak = Math.max(...p.days.map((day) => dayValue(p, day)), 0);
  const wrap = element("div", "chart");

  for (const day of p.days) {
    const column = element("div", "chart-col");
    const fill = element("div", "chart-bar");
    // A day with no usage keeps its column and shows an empty one, so the
    // fourteen days stay aligned to the same dates.
    fill.style.height =
      peak > 0 ? `${(dayValue(p, day) / peak) * 100}%` : "0%";
    if (day.date === p.today.date) fill.dataset.today = "true";
    column.title = `${day.date} · ${formatDayValue(p, day)}`;
    column.append(fill);
    wrap.append(column);
  }
  return wrap;
}

/** "2.5M", "148k", "920" — three significant figures is all that is read. */
function formatTokens(count) {
  if (count >= 1e6) return `${(count / 1e6).toFixed(1)}M`;
  if (count >= 1e3) return `${Math.round(count / 1e3)}k`;
  return String(count);
}

/** Short name for a model id, since the full one does not fit. */
function shortModel(id) {
  return id.replace(/^claude-/, "").replace(/\[.*\]$/, "");
}

/**
 * Which models today's cost went to — or today's tokens, for a provider
 * without prices. Worth showing because the tiers differ by a factor of ten,
 * so the mix explains an expensive day better than the total does.
 */
function modelsCard(p) {
  const weight = (m) => (p.priced ? m.costUsd : m.tokens.total);
  const total = p.byModel.reduce((sum, m) => sum + weight(m), 0);
  if (total <= 0) return null;

  const card = element("section", "card");
  card.append(element("div", "label", t.modelsToday));
  for (const model of p.byModel.slice(0, 4)) {
    const row = element("div", "row");
    row.append(element("span", "muted", shortModel(model.model)));
    row.append(
      element("span", "muted", `${Math.round((weight(model) / total) * 100)}%`),
    );
    card.append(row);
  }
  return card;
}

/**
 * Share of input volume served from cache. Normally around 99%; a fall means
 * something is invalidating the prompt prefix and quietly costing money.
 */
function cacheCard(p) {
  const card = element("section", "card");
  const row = element("div", "row");
  row.append(element("span", "label", t.cacheHitRate));
  const value = element(
    "span",
    "value",
    `${(p.cacheHitRate * 100).toFixed(1)}%`,
  );
  if (p.cacheHitRate < 0.9) value.dataset.level = "warn";
  row.append(value);
  card.append(row);
  return card;
}

function topProjectCard(p) {
  const top = p.byProject[0];
  if (!top) return null;

  const card = element("section", "card");
  const row = element("div", "row");
  row.append(element("span", "label", top.project || t.unknownProject));
  row.append(
    element(
      "span",
      "muted",
      p.priced ? formatMoney(top.costUsd) : formatTokens(top.tokens),
    ),
  );
  card.append(row);
  return card;
}

function sessionCard(p) {
  const session = p.currentSession;
  if (!session) return null;

  const card = element("section", "card");
  const row = element("div", "row");
  row.append(element("span", "label", t.currentSession));
  row.append(
    element(
      "span",
      "muted",
      p.priced
        ? formatMoney(session.costUsd)
        : formatTokens(session.tokens.total),
    ),
  );
  card.append(row);

  const tokens = session.tokens;
  card.append(
    element(
      "div",
      "muted",
      t.sessionTokens(
        formatTokens(tokens.output),
        formatTokens(tokens.cacheRead),
      ),
    ),
  );
  return card;
}

/** Says the limits could not be read, and offers to try again now. */
function limitsErrorCard(p) {
  const card = element("section", "card");
  const row = element("div", "row");
  row.append(element("span", "label", t.limits));
  const state = element("span", "value small", t.limitsUnavailable);
  state.dataset.level = "warn";
  row.append(state);
  card.append(row);

  const { code, detail } = p.limitsError;
  card.append(element("div", "muted", t.errors[code] ?? code));
  // Detail is the other program's own words, so it stays untranslated.
  if (detail) card.append(element("div", "muted detail", detail));

  if (p.canRetry) {
    const retry = element("button", "retry", t.retry);
    retry.addEventListener("click", () => {
      retry.disabled = true;
      retry.textContent = t.retrying;
      core.invoke("retry_usage").catch(() => {});
    });
    card.append(retry);
  }
  return card;
}

/**
 * Marks how old the shown limits are, so they are not read as current. A
 * provider the app cannot poll says the figures date from its last run.
 */
function staleNote(p) {
  const clock = formatClock(p.limitsReadAt);
  return element(
    "div",
    "muted note",
    p.canRetry ? t.readAt(clock) : t.asOfLastRun(p.name, clock),
  );
}

function noDataCard(p) {
  const card = element("section", "card");
  card.append(element("div", "muted", t.noData(p.name)));
  return card;
}

// -- rendering -------------------------------------------------------------

/** The cards of one provider, in a column of their own. */
function providerColumn(p) {
  const column = element("section", "provider");
  column.dataset.provider = p.id;
  column.append(element("div", "provider-name", p.name));

  if (!p.hasData && !p.limits && !p.limitsError) {
    column.append(noDataCard(p));
    return column;
  }

  const cards = settings.cards;
  const limits = p.limits;

  // Failing to read the limits is reported whether or not an older reading
  // survives, so the widget never shows a stale number as if it were current.
  if (p.limitsError) column.append(limitsErrorCard(p));

  if (limits) {
    if (cards.session && limits.session) {
      column.append(limitCard(t.sessionWindow, limits.session, cards.forecast));
    }
    if (cards.weekAll && limits.weekAll) {
      column.append(limitCard(t.weekAll, limits.weekAll, cards.forecast));
    }
    if (cards.weekModel && limits.weekModel) {
      column.append(
        limitCard(
          t.weekModel(limits.weekModel.modelName),
          limits.weekModel,
          cards.forecast,
        ),
      );
    }
    if (p.limitsStale && p.limitsReadAt) column.append(staleNote(p));
  }

  if (cards.costToday) column.append(todayCard(p));

  // Each of these returns null when it has nothing to say, so a card that is
  // switched on but empty leaves no blank strip behind.
  const optional = [
    [cards.models, modelsCard],
    [cards.cacheHitRate, cacheCard],
    [cards.topProject, topProjectCard],
    [cards.currentSession, sessionCard],
  ];
  for (const [enabled, build] of optional) {
    if (!enabled) continue;
    const card = build(p);
    if (card) column.append(card);
  }
  return column;
}

function render() {
  root.replaceChildren();

  if (!snapshot || !settings) {
    root.append(element("p", "empty", t.loading));
    return;
  }

  const shown = snapshot.providers.filter((p) =>
    settings.widgetProviders.includes(p.id),
  );
  root.dataset.layout = settings.layout;
  for (const p of shown) root.append(providerColumn(p));

  if (!root.childElementCount) {
    root.append(element("p", "empty", t.nothingToShow));
  }

  applyOpacity();
  tick();
  fitWindow(settings.layout === "columns" ? Math.max(shown.length, 1) : 1);
}

/**
 * Background opacity is a setting, so it is applied as a CSS variable rather
 * than baked into the stylesheet.
 */
function applyOpacity() {
  document.documentElement.style.setProperty(
    "--bg-alpha",
    String(settings.opacity),
  );
}

/**
 * Rewrites the countdowns. Runs every second so the time left stays honest
 * between polls, which are minutes apart.
 */
function tick() {
  if (!settings) return;
  const now = nowSeconds();
  for (const node of root.querySelectorAll(".countdown")) {
    const remaining = Number(node.dataset.resetsAt) - now;
    node.textContent =
      remaining > 0 ? t.remaining(formatDuration(remaining)) : t.resetting;
  }
}

/** Width of one provider's column, including the panel's own padding. */
const COLUMN_WIDTH = 260;

/** Keeps the window the size of whatever columns and cards are switched on. */
function fitWindow(columns) {
  const width = COLUMN_WIDTH * columns;
  root.style.width = `${width}px`;
  const height = Math.ceil(root.getBoundingClientRect().height);
  core.invoke("resize_widget", { width, height }).catch(() => {});
}

/**
 * Makes the whole surface a drag handle, the way a desktop widget behaves.
 *
 * `data-tauri-drag-region` only covers the element carrying it, not its
 * children, and this panel is nothing but children — cards, labels, bars — so
 * the attribute left almost nowhere to grab. Anything a person can actually
 * click keeps its own behaviour.
 */
function enableDragging() {
  root.addEventListener("mousedown", async (event_) => {
    if (event_.button !== 0) return;
    if (event_.target.closest("button, a, input, select, textarea")) return;
    event_.preventDefault();
    try {
      await tauriWindow.getCurrentWindow().startDragging();
    } catch {
      // Dragging is a convenience; losing it must not break the widget.
    }
  });
}

function useSettings(next) {
  settings = next;
  t = stringsFor(settings.language);
}

async function main() {
  enableDragging();
  useSettings(await core.invoke("get_settings"));
  snapshot = await core.invoke("get_snapshot");
  render();

  await event.listen("snapshot", (e) => {
    snapshot = e.payload;
    render();
  });
  await event.listen("settings", (e) => {
    useSettings(e.payload);
    render();
  });
  setInterval(tick, 1000);
}

main();
