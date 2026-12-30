import { escapeHtml, renderSafeMarkdown } from "../markdown";
import type { ViewerPayload } from "../types";
import { renderFileTypeIconHtml } from "./file_icons";
import { ICONS } from "./icons";

export interface ViewerUiState {
  payload: ViewerPayload;
  rawMode: boolean;
  zoom: number; // 0 = fit-to-width, otherwise percentage e.g. 100
  sourceSkillName?: string;
}

export interface WebPreviewUiState {
  url: string;
  draftUrl: string;
  pausedForModal: boolean;
  error: string | null;
}

export function parseMarkdownFrontmatter(raw: string): {
  name: string | null;
  description: string | null;
  body: string;
} {
  const normalized = raw.replace(/\r\n/g, "\n");
  if (!normalized.startsWith("---\n")) {
    return { name: null, description: null, body: normalized };
  }
  const closingIdx = normalized.indexOf("\n---\n", 4);
  if (closingIdx < 0) {
    return { name: null, description: null, body: normalized };
  }
  const fm = normalized.slice(4, closingIdx);
  const body = normalized.slice(closingIdx + 5).replace(/^\n+/, "");
  let name: string | null = null;
  let description: string | null = null;
  const lines = fm.split("\n");
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (trimmed.startsWith("name:")) {
      name = trimmed
        .slice("name:".length)
        .trim()
        .replace(/^["']|["']$/g, "");
    } else if (trimmed.startsWith("description:")) {
      const rest = trimmed.slice("description:".length).trim();
      if (rest === ">" || rest === "|" || rest === ">-" || rest === "|-") {
        const blockLines: string[] = [];
        while (i + 1 < lines.length && /^\s+/.test(lines[i + 1])) {
          i += 1;
          blockLines.push(lines[i].trim());
        }
        description = blockLines.join(rest.startsWith(">") ? " " : "\n").trim();
      } else {
        description = rest.replace(/^["']|["']$/g, "");
      }
    }
  }
  return { name, description, body };
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function renderCodeLinesHtml(
  content: string,
  startLine: number | null,
  endLine: number | null,
): string {
  const lines = content.replace(/\r\n/g, "\n").split("\n");
  const lo = startLine ?? -1;
  const hi = endLine ?? lo;
  return lines
    .map((line, idx) => {
      const lineNum = idx + 1;
      const highlighted = lo > 0 && lineNum >= lo && lineNum <= hi;
      return `<div class="rg-code-line${highlighted ? " is-highlighted" : ""}" data-line="${lineNum}"><span class="rg-code-ln">${lineNum}</span><span class="rg-code-src">${escapeHtml(line)}</span></div>`;
    })
    .join("");
}

export function renderUniversalViewerHtml(
  viewer: ViewerUiState | null,
  canBack: boolean,
  canForward: boolean,
  isInDiff: boolean,
): string {
  if (!viewer) {
    return `<div style="padding:16px;color:var(--text-muted);font-size:12.5px">Click any file path, <code>file://</code> link, Markdown doc, image, video, artifact, rule, or skill pill to inspect it here.</div>`;
  }

  const p = viewer.payload;
  const isSvg = p.mime_type === "image/svg+xml" || p.path.toLowerCase().endsWith(".svg");
  const supportsRawToggle = p.kind === "markdown" || isSvg;
  const breadcrumb = (p.project_rel_path || p.path)
    .replace(/^[\\/]+/, "")
    .split(/[\\/]/)
    .filter(Boolean)
    .slice(-4)
    .join(" › ");
  const iconHtml = renderFileTypeIconHtml(p.path, "rg-file-icon-inline", true);
  const lineTag =
    p.start_line != null
      ? p.end_line && p.end_line !== p.start_line
        ? `#L${p.start_line}-${p.end_line}`
        : `#L${p.start_line}`
      : "";

  const toolbarHtml = `
    <div class="rg-skill-doc-toolbar rg-viewer-toolbar">
      <div class="rg-viewer-nav-group">
        <button type="button" class="rg-mini-btn" data-action="viewer-nav-back"${canBack ? "" : " disabled"} title="Back">${ICONS.chevronLeft}</button>
        <button type="button" class="rg-mini-btn" data-action="viewer-nav-forward"${canForward ? "" : " disabled"} title="Forward">${ICONS.chevronRight}</button>
        <span class="rg-skill-breadcrumb" title="${escapeHtml(p.path)}${escapeHtml(lineTag)}">
          ${iconHtml}
          <span>${escapeHtml(breadcrumb || p.display_name)}${escapeHtml(lineTag)}</span>
        </span>
      </div>
      <div class="rg-skill-toolbar-actions">
        ${
          supportsRawToggle
            ? `<div class="rg-skill-mode-switch" role="group" aria-label="View mode">
                 <button type="button" class="rg-skill-mode-btn${!viewer.rawMode ? " is-active" : ""}" data-action="set-viewer-raw" data-viewer-raw="false">Preview</button>
                 <button type="button" class="rg-skill-mode-btn${viewer.rawMode ? " is-active" : ""}" data-action="set-viewer-raw" data-viewer-raw="true">Raw</button>
               </div>`
            : ""
        }
        ${
          p.kind === "image" && !viewer.rawMode
            ? `<div class="rg-skill-mode-switch">
                 <button type="button" class="rg-skill-mode-btn" data-action="viewer-zoom" data-zoom-op="out" title="Zoom out">-</button>
                 <button type="button" class="rg-skill-mode-btn${viewer.zoom === 0 ? " is-active" : ""}" data-action="viewer-zoom" data-zoom-op="fit" title="Fit width">Fit</button>
                 <button type="button" class="rg-skill-mode-btn" data-action="viewer-zoom" data-zoom-op="in" title="Zoom in">+</button>
               </div>`
            : ""
        }
        ${
          isInDiff && p.project_rel_path
            ? `<button type="button" class="rg-mini-btn" data-action="jump-to-diff-file" data-file-path="${escapeHtml(p.project_rel_path)}" title="Inspect Git diff">Diff</button>`
            : ""
        }
        ${
          p.project_rel_path
            ? `<button type="button" class="rg-mini-btn" data-action="mention-preview-file" data-file-path="${escapeHtml(p.project_rel_path)}" title="Mention in composer">@</button>`
            : ""
        }
        ${
          p.content
            ? `<button type="button" class="rg-mini-btn" data-action="copy-right-preview" title="Copy file contents">Copy</button>`
            : `<button type="button" class="rg-mini-btn" data-action="copy-viewer-path" title="Copy file path">Path</button>`
        }
        <button type="button" class="rg-mini-btn" data-action="open-viewer-external" title="Open with default OS app">Open</button>
      </div>
    </div>
  `;

  let bodyHtml = "";
  const previewId = viewer.sourceSkillName
    ? "right-panel-skill-preview"
    : "right-panel-viewer-body";

  if (p.kind === "markdown" && !viewer.rawMode) {
    const parsed = parseMarkdownFrontmatter(p.content);
    const metaCard =
      (viewer.sourceSkillName || parsed.name || parsed.description) &&
      (parsed.name || parsed.description)
        ? `
        <div class="rg-skill-frontmatter-card">
          ${parsed.name ? `<div class="rg-skill-fm-row"><span class="rg-skill-fm-key">name</span><span class="rg-skill-fm-val">${escapeHtml(parsed.name)}</span></div>` : ""}
          ${parsed.description ? `<div class="rg-skill-fm-row"><span class="rg-skill-fm-key">description</span><span class="rg-skill-fm-val">${escapeHtml(parsed.description)}</span></div>` : ""}
        </div>
      `
        : "";
    bodyHtml = `
      <div class="rg-skill-preview-scroll rg-viewer-scroll" id="${previewId}" data-viewer-base-path="${escapeHtml(p.path)}">
        ${metaCard}
        <div class="rg-markdown rg-artifact-preview">${renderSafeMarkdown(parsed.body)}</div>
      </div>
    `;
  } else if (p.kind === "image" && !viewer.rawMode && p.media_url) {
    const imgStyle =
      viewer.zoom > 0
        ? `width:${viewer.zoom}%;max-width:none`
        : "max-width:100%;max-height:100%";
    bodyHtml = `
      <div class="rg-viewer-media-stage" id="${previewId}">
        <div class="rg-viewer-media-meta">${escapeHtml(p.display_name)} · ${escapeHtml(p.mime_type)} · ${escapeHtml(formatBytes(p.size_bytes))}</div>
        <div class="rg-viewer-image-frame">
          <img src="${escapeHtml(p.media_url)}" alt="${escapeHtml(p.display_name)}" class="rg-viewer-image" style="${imgStyle}" />
        </div>
      </div>
    `;
  } else if (p.kind === "video" && p.media_url) {
    bodyHtml = `
      <div class="rg-viewer-media-stage" id="${previewId}">
        <div class="rg-viewer-media-meta">${escapeHtml(p.display_name)} · ${escapeHtml(p.mime_type)} · ${escapeHtml(formatBytes(p.size_bytes))}</div>
        <video controls preload="metadata" class="rg-viewer-video" id="right-viewer-video" src="${escapeHtml(p.media_url)}"></video>
        <div class="rg-viewer-codec-fallback" id="right-viewer-codec-fallback" hidden>
          <div style="font-weight:600;margin-bottom:4px">Video codec unavailable in embedded WebView</div>
          <div style="font-size:12px;color:var(--text-muted);margin-bottom:10px">
            This OS WebView lacks a decoder for ${escapeHtml(p.mime_type)} (e.g. H.264 on minimal Linux GStreamer). Open it directly in your system media player instead.
          </div>
          <button type="button" class="rg-btn-primary" data-action="open-viewer-external">Open in System Player</button>
        </div>
      </div>
    `;
  } else if (p.kind === "audio" && p.media_url) {
    bodyHtml = `
      <div class="rg-viewer-media-stage" id="${previewId}">
        <div class="rg-viewer-media-meta">${escapeHtml(p.display_name)} · ${escapeHtml(p.mime_type)} · ${escapeHtml(formatBytes(p.size_bytes))}</div>
        <audio controls preload="metadata" style="width:100%;margin-top:16px" src="${escapeHtml(p.media_url)}"></audio>
      </div>
    `;
  } else if (p.kind === "pdf" && p.media_url) {
    bodyHtml = `
      <div class="rg-viewer-media-stage" id="${previewId}" style="padding:0">
        <div class="rg-viewer-media-meta" style="padding:8px 12px;display:flex;justify-content:space-between;align-items:center">
          <span>${escapeHtml(p.display_name)} · PDF · ${escapeHtml(formatBytes(p.size_bytes))}</span>
          <button type="button" class="rg-mini-btn" data-action="open-viewer-external">Open External</button>
        </div>
        <iframe src="${escapeHtml(p.media_url)}" class="rg-viewer-pdf" title="${escapeHtml(p.display_name)}"></iframe>
      </div>
    `;
  } else if (p.kind === "binary") {
    bodyHtml = `
      <div class="rg-viewer-media-stage" id="${previewId}">
        <div style="font-weight:600;margin-bottom:6px">${escapeHtml(p.display_name)}</div>
        <div style="font-size:12px;color:var(--text-muted);margin-bottom:12px">Binary file (${escapeHtml(formatBytes(p.size_bytes))})</div>
        <button type="button" class="rg-btn-primary" data-action="open-viewer-external">Open with Default App</button>
      </div>
    `;
  } else {
    bodyHtml = `
      <div class="rg-code-viewer" id="${previewId}">
        ${renderCodeLinesHtml(p.content, p.start_line, p.end_line)}
      </div>
    `;
  }

  return `
    ${toolbarHtml}
    <div class="rg-right-preview-wrap">${bodyHtml}</div>
  `;
}

export function renderWebPreviewTabHtml(web: WebPreviewUiState | null): string {
  const curUrl = web?.url || "https://antigravity.google";
  const draftUrl = web?.draftUrl ?? curUrl;
  return `
    <div class="rg-web-toolbar">
      <div class="rg-web-nav-btns">
        <button type="button" class="rg-mini-btn" data-action="web-nav-back" title="Back">&lt;</button>
        <button type="button" class="rg-mini-btn" data-action="web-nav-forward" title="Forward">&gt;</button>
        <button type="button" class="rg-mini-btn" data-action="web-reload" title="Reload">${ICONS.refresh}</button>
      </div>
      <input
        type="url"
        id="right-web-url-input"
        class="rg-search-input rg-web-url-input"
        value="${escapeHtml(draftUrl)}"
        placeholder="https://..."
      />
      <button type="button" class="rg-mini-btn" data-action="web-go-url" title="Navigate">Go</button>
      <button type="button" class="rg-mini-btn" data-action="web-open-external" title="Open in External Browser">${ICONS.globe}</button>
      <button type="button" class="rg-mini-btn" data-action="web-close-tab" title="Destroy WebView & Close">${ICONS.close}</button>
    </div>
    ${
      web?.error
        ? `<div class="rg-web-error">${escapeHtml(web.error)}</div>`
        : ""
    }
    <div class="rg-web-stage" id="right-web-stage" data-web-url="${escapeHtml(curUrl)}">
      ${
        web?.pausedForModal
          ? `<div class="rg-web-stage-msg">Web preview paused while overlay menu or dialog is open.</div>`
          : `<div class="rg-web-stage-msg">Loading embedded browser view for <code>${escapeHtml(curUrl)}</code>...</div>`
      }
    </div>
  `;
}
