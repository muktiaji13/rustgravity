import DOMPurify from "dompurify";
import { Marked, type Tokens } from "marked";
import { renderFileTypeIconHtml } from "./ui/file_icons";

export function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

const DOUBLE_TILDE_DEL_RE =
  /^(~~)(?=[^\s~])((?:\\.|[^\\])*?(?:\\.|[^\s~\\]))~~(?=[^~]|$)/;

const markedInstance = new Marked({
  gfm: true,
  breaks: true,
  renderer: {
    code({ text, lang }: Tokens.Code) {
      const cleanLang = escapeHtml((lang || "text").trim() || "text");
      const escapedCode = escapeHtml(text);
      return `<pre data-rg-lang="${cleanLang}"><code>${escapedCode}</code></pre>`;
    },
    link(this: { parser: { parseInline(tokens: Tokens.Generic[]): string } }, { href, title, tokens }: Tokens.Link) {
      const safeHref = escapeHtml(href || "#");
      const titleAttr = title ? ` title="${escapeHtml(title)}"` : "";
      const innerHtml = this.parser.parseInline(tokens);
      return `<a href="${safeHref}"${titleAttr} target="_blank" rel="noopener noreferrer">${innerHtml}</a>`;
    },
  },
});

markedInstance.use({
  tokenizer: {
    del(src: string) {
      const cap = DOUBLE_TILDE_DEL_RE.exec(src);
      if (!cap) {
        return undefined;
      }
      return {
        type: "del",
        raw: cap[0],
        text: cap[2],
        tokens: this.lexer.inlineTokens(cap[2]),
      };
    },
  },
});

const MAX_MD_CACHE = 300;
const mdRenderCache = new Map<string, string>();

export function renderSafeMarkdown(md: string): string {
  if (!md) {
    return "";
  }
  const cached = mdRenderCache.get(md);
  if (cached !== undefined) {
    return cached;
  }
  const parsed = markedInstance.parse(md);
  const rawHtml = typeof parsed === "string" ? parsed : "";

  // Strictly forbid interactive controls & arbitrary data-* attributes from untrusted Markdown
  const cleanHtml = DOMPurify.sanitize(rawHtml, {
    USE_PROFILES: { html: true },
    ALLOW_DATA_ATTR: false,
    ADD_ATTR: ["target", "rel", "title", "data-rg-lang"],
    ALLOWED_URI_REGEXP:
      /^(?:(?:(?:f|ht)tps?|file|mailto|tel|callto|sms|cid|xmpp):|[^a-z]|[a-z+.\-]+(?:[^a-z+.\-:]|$))/i,
    FORBID_TAGS: [
      "script",
      "style",
      "iframe",
      "object",
      "embed",
      "form",
      "button",
      "input",
      "select",
      "textarea",
    ],
  });

  // Wrap sanitized <pre data-rg-lang="..."><code>...</code></pre> blocks with trusted code headers
  const rendered = cleanHtml.replace(
    /<pre data-rg-lang="([^"]*)"><code>([\s\S]*?)<\/code><\/pre>/g,
    (_match, lang: string, codeBody: string) =>
      [
        `<div class="rg-code-block">`,
        `<div class="code-block-header">`,
        `<span class="code-lang">${lang || "text"}</span>`,
        `<div class="code-actions">`,
        `<button type="button" class="code-quote-btn" data-code-action="quote-code" title="Insert snippet into prompt">@</button>`,
        `<button type="button" class="code-copy-btn" data-code-action="copy-code" title="Copy code">Copy</button>`,
        `</div>`,
        `</div>`,
        `<pre><code>${codeBody}</code></pre>`,
        `</div>`,
      ].join(""),
  );

  // Inject crisp file-type SVG icons only for sanitized file:// links
  const withFileIcons = rendered.replace(
    /<a\b([^>]*?)\bhref="(file:\/\/[^"]*)"([^>]*)>([\s\S]*?)<\/a>/gi,
    (_match, before: string, href: string, after: string, inner: string) => {
      const iconHtml = renderFileTypeIconHtml(href, "rg-file-icon-inline", true);
      if (!iconHtml) {
        return `<a${before} href="${href}"${after}>${inner}</a>`;
      }
      return `<a${before} href="${href}"${after} class="rg-file-link">${iconHtml}<span>${inner}</span></a>`;
    },
  );

  if (mdRenderCache.size >= MAX_MD_CACHE) {
    const oldestKey = mdRenderCache.keys().next().value;
    if (oldestKey !== undefined) {
      mdRenderCache.delete(oldestKey);
    }
  }
  mdRenderCache.set(md, withFileIcons);
  return withFileIcons;
}
