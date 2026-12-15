import DOMPurify from "dompurify";
import { Marked } from "marked";

export function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

const markedInstance = new Marked({
  gfm: true,
  breaks: true,
  renderer: {
    code({ text, lang }: { text: string; lang?: string }) {
      const cleanLang = escapeHtml((lang || "text").trim() || "text");
      const escapedCode = escapeHtml(text);
      return [
        `<div class="rg-code-block">`,
        `<div class="code-block-header">`,
        `<span class="code-lang">${cleanLang}</span>`,
        `<div class="code-actions">`,
        `<button type="button" class="code-quote-btn" data-action="quote-code" title="Insert snippet into prompt">@</button>`,
        `<button type="button" class="code-copy-btn" data-action="copy-code" title="Copy code">Copy</button>`,
        `</div>`,
        `</div>`,
        `<pre><code>${escapedCode}</code></pre>`,
        `</div>`,
      ].join("");
    },
    link({ href, title, text }: { href: string; title?: string | null; text: string }) {
      const safeHref = escapeHtml(href || "#");
      const titleAttr = title ? ` title="${escapeHtml(title)}"` : "";
      return `<a href="${safeHref}"${titleAttr} target="_blank" rel="noopener noreferrer" data-action="external-link">${text}</a>`;
    },
  },
});

export function renderSafeMarkdown(md: string): string {
  if (!md) {
    return "";
  }
  const parsed = markedInstance.parse(md);
  const html = typeof parsed === "string" ? parsed : "";
  return DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    ADD_TAGS: ["button"],
    ADD_ATTR: ["data-action", "target", "rel", "type", "title"],
    FORBID_TAGS: ["script", "style", "iframe", "object", "embed", "form"],
  });
}
