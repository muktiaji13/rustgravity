import { escapeHtml } from "../markdown";
import type {
  ModelTokenRow,
  TokenAnalyticsSnapshot,
  TokenWindowTotals,
} from "../types";
import { ICONS } from "./icons";

export function formatTokenCount(n: number): string {
  if (!Number.isFinite(n) || n <= 0) {
    return "0";
  }
  return Math.round(n).toLocaleString("en-US");
}

export function formatCompactTokens(n: number): string {
  if (!Number.isFinite(n) || n <= 0) {
    return "0";
  }
  if (n >= 1_000_000_000) {
    return `${(n / 1_000_000_000).toFixed(2)}B`;
  }
  if (n >= 1_000_000) {
    return `${(n / 1_000_000).toFixed(1)}M`;
  }
  if (n >= 1_000) {
    return `${(n / 1_000).toFixed(1)}K`;
  }
  return String(Math.round(n));
}

function parseIntLoose(raw: string): number {
  const digits = raw.replace(/,/g, "").trim();
  const n = Number.parseInt(digits, 10);
  return Number.isFinite(n) ? n : 0;
}

function parseWindowLine(line: string): TokenWindowTotals | null {
  const m = line.match(
    /([\d,]+)\s+input\s*\|\s*([\d,]+)\s+output\s*\|\s*([\d,]+)\s+cache_read\s*\(([\d,]+)\s+direct/i,
  );
  if (!m) {
    return null;
  }
  return {
    input_tokens: parseIntLoose(m[1]),
    output_tokens: parseIntLoose(m[2]),
    cache_read_tokens: parseIntLoose(m[3]),
    direct_io_tokens: parseIntLoose(m[4]),
  };
}

export function parseTokenAnalyticsFromRawText(
  raw: string,
): TokenAnalyticsSnapshot | null {
  if (!raw || !raw.trim()) {
    return null;
  }
  const zeroWindow = (): TokenWindowTotals => ({
    input_tokens: 0,
    output_tokens: 0,
    cache_read_tokens: 0,
    direct_io_tokens: 0,
  });
  let last24 = zeroWindow();
  let allTime = zeroWindow();
  let matched = false;
  const rawModels: Array<{
    model: string;
    input_tokens: number;
    output_tokens: number;
    cache_read_tokens: number;
    direct_io_tokens: number;
  }> = [];

  for (const line of raw.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (trimmed.startsWith("Last 24h")) {
      const parsed = parseWindowLine(trimmed);
      if (parsed) {
        last24 = parsed;
        matched = true;
      }
      continue;
    }
    if (trimmed.startsWith("All-Time")) {
      const parsed = parseWindowLine(trimmed);
      if (parsed) {
        allTime = parsed;
        matched = true;
      }
      continue;
    }
    const modelMatch = trimmed.match(
      /^(\S+)\s+in:\s*([\d,]+)\s*\|\s*out:\s*([\d,]+)\s*\|\s*cache:\s*([\d,]+)/i,
    );
    if (modelMatch) {
      const inputTokens = parseIntLoose(modelMatch[2]);
      const outputTokens = parseIntLoose(modelMatch[3]);
      const cacheTokens = parseIntLoose(modelMatch[4]);
      rawModels.push({
        model: modelMatch[1],
        input_tokens: inputTokens,
        output_tokens: outputTokens,
        cache_read_tokens: cacheTokens,
        direct_io_tokens: inputTokens + outputTokens,
      });
      matched = true;
    }
  }

  if (!matched) {
    return null;
  }

  const totalDirect =
    allTime.direct_io_tokens ||
    rawModels.reduce((acc, m) => acc + m.direct_io_tokens, 0);
  const models: ModelTokenRow[] = rawModels.map((m) => ({
    ...m,
    share_fraction: totalDirect > 0 ? m.direct_io_tokens / totalDirect : 0,
  }));

  return {
    fetched_at_ms: Date.now(),
    scanned_conversations: 0,
    last_24h: last24,
    all_time: allTime,
    models,
  };
}

export function formatTokenAnalyticsMarkdownTable(
  snap: TokenAnalyticsSnapshot,
): string {
  const header = [
    "### Local Token Analytics",
    `- Last 24h: ${formatTokenCount(snap.last_24h.direct_io_tokens)} direct I/O (${formatTokenCount(snap.last_24h.input_tokens)} in / ${formatTokenCount(snap.last_24h.output_tokens)} out / ${formatTokenCount(snap.last_24h.cache_read_tokens)} cache_read)`,
    `- All-Time: ${formatTokenCount(snap.all_time.direct_io_tokens)} direct I/O (${formatTokenCount(snap.all_time.input_tokens)} in / ${formatTokenCount(snap.all_time.output_tokens)} out / ${formatTokenCount(snap.all_time.cache_read_tokens)} cache_read)`,
    "",
    "| Model | Direct I/O | Input | Output | Cache Read | Share |",
    "| --- | ---: | ---: | ---: | ---: | ---: |",
  ];
  const rows = snap.models.map(
    (m) =>
      `| ${m.model} | ${formatTokenCount(m.direct_io_tokens)} | ${formatTokenCount(m.input_tokens)} | ${formatTokenCount(m.output_tokens)} | ${formatTokenCount(m.cache_read_tokens)} | ${(m.share_fraction * 100).toFixed(1)}% |`,
  );
  return [...header, ...rows].join("\n");
}

function renderSummaryCard(title: string, win: TokenWindowTotals): string {
  const totalWithCache = win.input_tokens + win.cache_read_tokens;
  const hitPct =
    totalWithCache > 0
      ? Math.round((win.cache_read_tokens / totalWithCache) * 100)
      : 0;
  return `
    <div class="rg-analytics-kpi">
      <div class="rg-analytics-kpi-head">
        <span>${escapeHtml(title)}</span>
        <span class="rg-status-pill">${hitPct}% cache hit</span>
      </div>
      <div class="rg-analytics-kpi-main" title="${escapeHtml(formatTokenCount(win.direct_io_tokens))} direct tokens">
        ${escapeHtml(formatCompactTokens(win.direct_io_tokens))}
        <span class="rg-analytics-kpi-unit">direct I/O</span>
      </div>
      <div class="rg-analytics-kpi-grid">
        <div><span>Input</span><strong>${escapeHtml(formatTokenCount(win.input_tokens))}</strong></div>
        <div><span>Output</span><strong>${escapeHtml(formatTokenCount(win.output_tokens))}</strong></div>
        <div><span>Cache Read</span><strong>${escapeHtml(formatTokenCount(win.cache_read_tokens))}</strong></div>
      </div>
    </div>
  `;
}

export function renderTokenAnalyticsSectionHtml(
  snap: TokenAnalyticsSnapshot | null,
  loading = false,
): string {
  if (!snap && !loading) {
    return "";
  }
  if (!snap && loading) {
    return `
      <div class="rg-settings-group" style="padding:14px 16px">
        <div style="font-weight:600;font-size:13px;margin-bottom:4px">Local Token Analytics</div>
        <div style="font-size:12px;color:var(--text-muted)">Scanning ~/.gemini transcripts...</div>
      </div>
    `;
  }
  if (!snap) {
    return "";
  }

  const maxDirect = snap.models.reduce(
    (mx, row) => Math.max(mx, row.direct_io_tokens),
    1,
  );
  const rowsHtml =
    snap.models.length > 0
      ? snap.models
          .map((m) => {
            const barWidth = Math.max(
              3,
              Math.round((m.direct_io_tokens / maxDirect) * 100),
            );
            const shareText = `${(m.share_fraction * 100).toFixed(1)}%`;
            return `
              <tr>
                <td class="rg-td-model">
                  <div class="rg-td-model-name">${escapeHtml(m.model)}</div>
                  <div class="rg-td-bar-track"><div class="rg-td-bar-fill" style="width:${barWidth}%"></div></div>
                </td>
                <td class="rg-td-num"><strong>${escapeHtml(formatTokenCount(m.direct_io_tokens))}</strong></td>
                <td class="rg-td-num">${escapeHtml(formatTokenCount(m.input_tokens))}</td>
                <td class="rg-td-num">${escapeHtml(formatTokenCount(m.output_tokens))}</td>
                <td class="rg-td-num">${escapeHtml(formatTokenCount(m.cache_read_tokens))}</td>
                <td class="rg-td-num rg-td-share">${escapeHtml(shareText)}</td>
              </tr>
            `;
          })
          .join("")
      : `<tr><td colspan="6" style="text-align:center;color:var(--text-muted);padding:14px">No model token usage recorded yet.</td></tr>`;

  return `
    <div class="rg-analytics-section">
      <div class="rg-analytics-header">
        <div>
          <div style="font-weight:600;font-size:13.5px">Local Token Usage</div>
          <div style="font-size:11.5px;color:var(--text-muted)">
            Aggregated from <code>~/.gemini</code> transcripts${snap.scanned_conversations > 0 ? ` (${snap.scanned_conversations} conversations)` : ""}
          </div>
        </div>
        <button type="button" class="rg-btn-secondary" style="display:inline-flex;align-items:center;gap:5px" data-action="copy-token-table">
          ${ICONS.copy}<span>Copy Table</span>
        </button>
      </div>

      <div class="rg-analytics-kpis">
        ${renderSummaryCard("Last 24h", snap.last_24h)}
        ${renderSummaryCard("All-Time", snap.all_time)}
      </div>

      <div class="rg-analytics-table-wrap">
        <table class="rg-analytics-table" aria-label="Top Models Token Usage">
          <thead>
            <tr>
              <th>Model</th>
              <th class="rg-td-num">Direct I/O</th>
              <th class="rg-td-num">Input</th>
              <th class="rg-td-num">Output</th>
              <th class="rg-td-num">Cache Read</th>
              <th class="rg-td-num">Share</th>
            </tr>
          </thead>
          <tbody>
            ${rowsHtml}
          </tbody>
        </table>
      </div>
    </div>
  `;
}
