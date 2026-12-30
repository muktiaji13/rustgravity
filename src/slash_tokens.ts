import { escapeHtml } from "./markdown";
import type { CustomizationsSnapshot } from "./types";
import { SLASH_COMMANDS } from "./ui/composer";

export interface ResolvedSlashToken {
  kind: "command" | "skill";
  name: string;
  pillLabel: string;
  copyText: string;
  description: string;
  path?: string;
}

const EXPLICIT_SLASH_LINK_RE =
  /\[([^\]\r\n]+)\]\(slashCommand;([a-zA-Z0-9._-]+)\)/g;

const COMBINED_SLASH_TOKEN_RE =
  /\[([^\]\r\n]+)\]\(slashCommand;([a-zA-Z0-9._-]+)\)|(^|[\s(])\/([a-zA-Z0-9._-]+)(?=$|[\s),.!?:;\]])/g;

export function buildSlashLookupMap(
  customizations: CustomizationsSnapshot | null,
): Map<string, ResolvedSlashToken> {
  const map = new Map<string, ResolvedSlashToken>();
  for (const c of SLASH_COMMANDS) {
    const clean = c.cmd.replace(/^\/+/, "");
    map.set(clean.toLowerCase(), {
      kind: "command",
      name: clean,
      pillLabel: `/${clean}`,
      copyText: `[/${clean}](slashCommand;${clean})`,
      description: c.desc,
    });
  }
  for (const s of customizations?.skills ?? []) {
    const key = s.name.toLowerCase();
    if (!map.has(key)) {
      map.set(key, {
        kind: "skill",
        name: s.name,
        pillLabel: s.name,
        copyText: `[${s.name}](slashCommand;${s.name})`,
        description: s.description || "Installed Antigravity skill",
        path: s.path,
      });
    }
  }
  return map;
}

function resolveExplicitSlashLink(
  label: string,
  target: string,
  lookup: Map<string, ResolvedSlashToken>,
): ResolvedSlashToken {
  const found = lookup.get(target.toLowerCase());
  if (found) {
    return found;
  }
  const trimmedLabel = label.trim();
  const isCmd = trimmedLabel.startsWith("/");
  return {
    kind: isCmd ? "command" : "skill",
    name: target,
    pillLabel: trimmedLabel || (isCmd ? `/${target}` : target),
    copyText: `[${trimmedLabel || target}](slashCommand;${target})`,
    description: isCmd ? `Slash command /${target}` : `Antigravity skill: ${target}`,
  };
}

/**
 * Converts standalone known `/skill` and `/command` tokens into Antigravity's
 * clipboard format (`[skill](slashCommand;skill)` and `[/cmd](slashCommand;cmd)`),
 * while leaving file paths (`/home/...`) and existing slashCommand links intact.
 */
export function serializeTextWithSlashLinks(
  text: string,
  customizations: CustomizationsSnapshot | null,
): string {
  if (!text) return text;
  const lookup = buildSlashLookupMap(customizations);
  return text.replace(
    COMBINED_SLASH_TOKEN_RE,
    (full, expLabel, expTarget, prefix, bareName) => {
      if (expTarget) {
        return `[${expLabel}](slashCommand;${expTarget})`;
      }
      const entry = bareName ? lookup.get(String(bareName).toLowerCase()) : undefined;
      if (!entry) {
        return full;
      }
      return `${prefix ?? ""}${entry.copyText}`;
    },
  );
}

/**
 * Converts `[label](slashCommand;target)` back to `/target` when dispatching
 * prompts to `agy` CLI stdin, matching Antigravity's `<USER_REQUEST>` payload.
 */
export function normalizeSlashLinksForCli(text: string): string {
  if (!text) return text;
  return text.replace(EXPLICIT_SLASH_LINK_RE, (_full, _label, target) => `/${target}`);
}

/**
 * Renders HTML for the synced `#composer-highlight-backdrop` layer so invoked
 * `/skill`, `/command`, and `[...](slashCommand;...)` tokens appear in blue while typing.
 */
export function renderComposerHighlightHtml(
  text: string,
  customizations: CustomizationsSnapshot | null,
): string {
  if (!text) {
    return "";
  }
  const lookup = buildSlashLookupMap(customizations);
  let out = "";
  let lastIndex = 0;
  COMBINED_SLASH_TOKEN_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = COMBINED_SLASH_TOKEN_RE.exec(text)) !== null) {
    const [full, _expLabel, expTarget, prefix, bareName] = match;
    if (expTarget) {
      out += escapeHtml(text.slice(lastIndex, match.index));
      out += `<mark class="rg-composer-slash-token">${escapeHtml(full)}</mark>`;
      lastIndex = match.index + full.length;
      continue;
    }
    const entry = bareName ? lookup.get(String(bareName).toLowerCase()) : undefined;
    if (entry) {
      const pre = prefix ?? "";
      const tokenStart = match.index + pre.length;
      const tokenStr = `/${bareName}`;
      out += escapeHtml(text.slice(lastIndex, tokenStart));
      out += `<mark class="rg-composer-slash-token">${escapeHtml(tokenStr)}</mark>`;
      lastIndex = tokenStart + tokenStr.length;
    }
  }
  out += escapeHtml(text.slice(lastIndex));
  if (text.endsWith("\n")) {
    out += " ";
  }
  return out;
}

/**
 * Renders a sent user message bubble with interactive blue Antigravity skill/command pills.
 */
export function renderUserPromptWithPillsHtml(
  text: string,
  customizations: CustomizationsSnapshot | null,
  badgeSvg: string,
): string {
  if (!text) {
    return "";
  }
  const lookup = buildSlashLookupMap(customizations);
  let out = "";
  let lastIndex = 0;
  COMBINED_SLASH_TOKEN_RE.lastIndex = 0;
  let match: RegExpExecArray | null;

  const renderPill = (entry: ResolvedSlashToken): string => {
    const actionAttrs =
      entry.kind === "skill"
        ? ` data-action="open-skill-doc" data-skill-name="${escapeHtml(entry.name)}"`
        : ` data-action="noop-command-pill"`;
    return `<button type="button" class="rg-slash-pill is-${entry.kind}"${actionAttrs} data-slash-copy="${escapeHtml(entry.copyText)}" data-tooltip="${escapeHtml(entry.description)}" title="${escapeHtml(entry.description)}"><span class="rg-slash-pill-icon">${badgeSvg}</span><span class="rg-slash-pill-label">${escapeHtml(entry.pillLabel)}</span></button>`;
  };

  while ((match = COMBINED_SLASH_TOKEN_RE.exec(text)) !== null) {
    const [full, expLabel, expTarget, prefix, bareName] = match;
    if (expTarget) {
      out += escapeHtml(text.slice(lastIndex, match.index));
      out += renderPill(resolveExplicitSlashLink(expLabel, expTarget, lookup));
      lastIndex = match.index + full.length;
      continue;
    }
    const entry = bareName ? lookup.get(String(bareName).toLowerCase()) : undefined;
    if (entry) {
      const pre = prefix ?? "";
      const tokenStart = match.index + pre.length;
      const tokenStr = `/${bareName}`;
      out += escapeHtml(text.slice(lastIndex, tokenStart));
      out += renderPill(entry);
      lastIndex = tokenStart + tokenStr.length;
    }
  }
  out += escapeHtml(text.slice(lastIndex));
  return out;
}
