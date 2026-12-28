import { escapeHtml } from "../markdown";

interface FileIconDef {
  ext: string;
  label: string;
  svg: string;
}

function badgeSvg(inner: string, viewBox = "0 0 16 16"): string {
  return `<svg width="14" height="14" viewBox="${viewBox}" fill="none" aria-hidden="true">${inner}</svg>`;
}

const KOTLIN_SVG = badgeSvg(
  `<polygon points="2,2 14,2 8,8 2,14" fill="#7F52FF"/><polygon points="2,14 8,8 14,14" fill="#C711E1"/><polygon points="2,2 9,2 2,9" fill="#F88909"/>`,
);

const TS_SVG = badgeSvg(
  `<rect x="1.5" y="1.5" width="13" height="13" rx="2.5" fill="#2B74B8"/><path d="M4.2 6.5h4.2M6.3 6.5v5.3" stroke="#fff" stroke-width="1.4" stroke-linecap="round"/><path d="M12.3 7.3c-.3-.6-.9-.8-1.5-.8-.8 0-1.4.4-1.4 1.1 0 .7.5 1 1.3 1.2l.5.1c.6.2.9.4.9.9s-.5.9-1.2.9c-.7 0-1.2-.3-1.5-.8" stroke="#fff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>`,
);

const TSX_SVG = badgeSvg(
  `<rect x="1.5" y="1.5" width="13" height="13" rx="2.5" fill="#0284C7"/><path d="M4.2 6.5h4.2M6.3 6.5v5.3" stroke="#fff" stroke-width="1.4" stroke-linecap="round"/><path d="m9.7 7 2.8 4.4M12.5 7 9.7 11.4" stroke="#fff" stroke-width="1.3" stroke-linecap="round"/>`,
);

const JS_SVG = badgeSvg(
  `<rect x="1.5" y="1.5" width="13" height="13" rx="2.5" fill="#F7DF1E"/><path d="M6.8 6.5v3.9c0 .9-.5 1.4-1.3 1.4-.5 0-.9-.2-1.2-.6" stroke="#18181B" stroke-width="1.4" stroke-linecap="round"/><path d="M12 7.3c-.3-.6-.8-.8-1.4-.8-.8 0-1.3.4-1.3 1 0 .6.4.9 1.2 1.1l.4.1c.6.2.9.4.9.9s-.5.9-1.1.9c-.7 0-1.1-.3-1.4-.7" stroke="#18181B" stroke-width="1.3" stroke-linecap="round"/>`,
);

const CSS_SVG = badgeSvg(
  `<path d="M6 3.5c-1.2 0-1.7.6-1.7 1.7v1.5c0 .7-.4 1.1-1 1.3.6.2 1 .6 1 1.3v1.5c0 1.1.5 1.7 1.7 1.7M10 3.5c1.2 0 1.7.6 1.7 1.7v1.5c0 .7.4 1.1 1 1.3-.6.2-1 .6-1 1.3v1.5c0 1.1-.5 1.7-1.7 1.7" stroke="#A78BFA" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>`,
);

const JSON_SVG = badgeSvg(
  `<path d="M6 3.5c-1.2 0-1.7.6-1.7 1.7v1.5c0 .7-.4 1.1-1 1.3.6.2 1 .6 1 1.3v1.5c0 1.1.5 1.7 1.7 1.7M10 3.5c1.2 0 1.7.6 1.7 1.7v1.5c0 .7.4 1.1 1 1.3-.6.2-1 .6-1 1.3v1.5c0 1.1-.5 1.7-1.7 1.7" stroke="#FBBF24" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>`,
);

const MD_SVG = badgeSvg(
  `<rect x="1.5" y="3" width="13" height="10" rx="2" stroke="#94A3B8" stroke-width="1.3"/><path d="M4 10.5V5.8l2 2.4 2-2.4v4.7M11 6v4m0 0-1.4-1.4M11 10l1.4-1.4" stroke="#E2E8F0" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>`,
);

const RUST_SVG = badgeSvg(
  `<circle cx="8" cy="8" r="5" stroke="#EA580C" stroke-width="1.7"/><circle cx="8" cy="8" r="1.8" fill="#EA580C"/><path d="M8 1.7v1.6M8 12.7v1.6M1.7 8h1.6M12.7 8h1.6M3.6 3.6l1.1 1.1M11.3 11.3l1.1 1.1M12.4 3.6l-1.1 1.1M4.7 11.3l-1.1 1.1" stroke="#EA580C" stroke-width="1.3" stroke-linecap="round"/>`,
);

const PY_SVG = badgeSvg(
  `<path d="M8 2.2c-2.2 0-2.1 1-2.1 1v1.4h2.2v.6H4.7S2.5 5 2.5 7.7s1.9 2.6 1.9 2.6h1V8.9s0-1.6 1.6-1.6h2.7s1.4 0 1.4-1.4V3.5S11.3 2.2 8 2.2Z" fill="#3B82F6"/><path d="M8 13.8c2.2 0 2.1-1 2.1-1v-1.4H7.9v-.6h3.4s2.2.2 2.2-2.5-1.9-2.6-1.9-2.6h-1v1.4s0 1.6-1.6 1.6H6.3s-1.4 0-1.4 1.4v2.4s-.2 1.3 3.1 1.3Z" fill="#FACC15"/>`,
);

const JAVA_SVG = badgeSvg(
  `<path d="M4.2 7.5h6.1v2.8a2.7 2.7 0 0 1-2.7 2.7H6.9a2.7 2.7 0 0 1-2.7-2.7V7.5Z" stroke="#FB923C" stroke-width="1.4"/><path d="M10.3 8.2h1.2a1.3 1.3 0 0 1 0 2.6h-1.2M6.2 5.4c0-.8.9-1.1.9-1.9M8.5 5.4c0-.8.9-1.1.9-1.9" stroke="#FB923C" stroke-width="1.3" stroke-linecap="round"/>`,
);

const GRADLE_SVG = badgeSvg(
  `<path d="M8 2.2 13.2 5.2v5.6L8 13.8 2.8 10.8V5.2L8 2.2Z" stroke="#38BDF8" stroke-width="1.4" stroke-linejoin="round"/><path d="M8 7.8v6M2.8 5.2 8 8l5.2-2.8" stroke="#38BDF8" stroke-width="1.2"/>`,
);

const MARKUP_SVG = badgeSvg(
  `<path d="M5.5 4.5 2.2 8l3.3 3.5M10.5 4.5 13.8 8l-3.3 3.5M9 3.5 7 12.5" stroke="#FB7185" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>`,
);

const SHELL_SVG = badgeSvg(
  `<rect x="1.8" y="2.5" width="12.4" height="11" rx="2" stroke="#4ADE80" stroke-width="1.3"/><path d="m4.5 6.2 2.2 1.8-2.2 1.8M8.3 10h3" stroke="#4ADE80" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>`,
);

const CONFIG_SVG = badgeSvg(
  `<path d="M3 4.5h10M3 8h10M3 11.5h10" stroke="#2DD4BF" stroke-width="1.4" stroke-linecap="round"/><circle cx="5.5" cy="4.5" r="1.2" fill="#2DD4BF"/><circle cx="10.5" cy="8" r="1.2" fill="#2DD4BF"/><circle cx="6.5" cy="11.5" r="1.2" fill="#2DD4BF"/>`,
);

const GO_SVG = badgeSvg(
  `<rect x="1.5" y="3.5" width="13" height="9" rx="2.5" fill="#00ADD8"/><path d="M7.2 6.3H4.7a1.7 1.7 0 0 0 0 3.4h2.1V8.1H5.8M11.6 8a1.6 1.6 0 1 1-3.2 0 1.6 1.6 0 0 1 3.2 0Z" stroke="#fff" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>`,
);

const CPP_SVG = badgeSvg(
  `<polygon points="8,1.8 13.5,5 13.5,11 8,14.2 2.5,11 2.5,5" fill="#2563EB"/><path d="M7.7 6.3a2 2 0 1 0 0 3.4M10.2 8h2M11.2 7v2" stroke="#fff" stroke-width="1.3" stroke-linecap="round"/>`,
);

const FILE_ICON_TABLE: Record<string, FileIconDef> = {
  kt: { ext: "kt", label: "Kotlin", svg: KOTLIN_SVG },
  kts: { ext: "kt", label: "Kotlin Script", svg: KOTLIN_SVG },
  ts: { ext: "ts", label: "TypeScript", svg: TS_SVG },
  mts: { ext: "ts", label: "TypeScript", svg: TS_SVG },
  cts: { ext: "ts", label: "TypeScript", svg: TS_SVG },
  tsx: { ext: "tsx", label: "TSX", svg: TSX_SVG },
  js: { ext: "js", label: "JavaScript", svg: JS_SVG },
  mjs: { ext: "js", label: "JavaScript", svg: JS_SVG },
  cjs: { ext: "js", label: "JavaScript", svg: JS_SVG },
  jsx: { ext: "jsx", label: "JSX", svg: TSX_SVG },
  css: { ext: "css", label: "CSS", svg: CSS_SVG },
  scss: { ext: "css", label: "SCSS", svg: CSS_SVG },
  sass: { ext: "css", label: "SASS", svg: CSS_SVG },
  less: { ext: "css", label: "LESS", svg: CSS_SVG },
  json: { ext: "json", label: "JSON", svg: JSON_SVG },
  jsonc: { ext: "json", label: "JSONC", svg: JSON_SVG },
  md: { ext: "md", label: "Markdown", svg: MD_SVG },
  mdx: { ext: "md", label: "MDX", svg: MD_SVG },
  rs: { ext: "rs", label: "Rust", svg: RUST_SVG },
  py: { ext: "py", label: "Python", svg: PY_SVG },
  java: { ext: "java", label: "Java", svg: JAVA_SVG },
  gradle: { ext: "gradle", label: "Gradle", svg: GRADLE_SVG },
  groovy: { ext: "gradle", label: "Groovy", svg: GRADLE_SVG },
  html: { ext: "html", label: "HTML", svg: MARKUP_SVG },
  htm: { ext: "html", label: "HTML", svg: MARKUP_SVG },
  xml: { ext: "xml", label: "XML", svg: MARKUP_SVG },
  svg: { ext: "svg", label: "SVG", svg: MARKUP_SVG },
  sh: { ext: "sh", label: "Shell", svg: SHELL_SVG },
  bash: { ext: "sh", label: "Bash", svg: SHELL_SVG },
  zsh: { ext: "sh", label: "Zsh", svg: SHELL_SVG },
  toml: { ext: "toml", label: "TOML", svg: CONFIG_SVG },
  yml: { ext: "yml", label: "YAML", svg: CONFIG_SVG },
  yaml: { ext: "yml", label: "YAML", svg: CONFIG_SVG },
  go: { ext: "go", label: "Go", svg: GO_SVG },
  c: { ext: "c", label: "C", svg: CPP_SVG },
  h: { ext: "h", label: "Header", svg: CPP_SVG },
  cpp: { ext: "cpp", label: "C++", svg: CPP_SVG },
  cc: { ext: "cpp", label: "C++", svg: CPP_SVG },
  cxx: { ext: "cpp", label: "C++", svg: CPP_SVG },
  hpp: { ext: "hpp", label: "C++ Header", svg: CPP_SVG },
};

/**
 * Extracts normalized file extension from a filesystem path, URI (`file://...#L1`),
 * or filename.
 */
export function extractFileExtension(rawPath: string): string | null {
  const clean = rawPath.split("#")[0].split("?")[0].trim().replace(/[\\/]+$/, "");
  if (!clean) {
    return null;
  }
  const parts = clean.split(/[\\/]/).filter(Boolean);
  const base = (parts[parts.length - 1] || clean).toLowerCase();
  const match = base.match(/\.([a-z0-9]{1,8})$/);
  return match ? match[1] : null;
}

/**
 * Renders a compact SVG file-type icon only for called file paths with known types,
 * falling back to a small text extension pill for unfamiliar extensions unless `iconOnly` is set.
 */
export function renderFileTypeIconHtml(
  pathOrExt: string,
  extraClass = "",
  knownOnly = false,
): string {
  const rawExt = pathOrExt.includes(".") || pathOrExt.includes("/") || pathOrExt.includes("\\")
    ? extractFileExtension(pathOrExt)
    : pathOrExt.toLowerCase();
  if (!rawExt) {
    return "";
  }
  const def = FILE_ICON_TABLE[rawExt];
  if (def) {
    const cls = extraClass ? `rg-file-icon ${extraClass}` : "rg-file-icon";
    return `<span class="${cls}" data-file-ext="${escapeHtml(def.ext)}" title="${escapeHtml(def.label)}" aria-hidden="true">${def.svg}</span>`;
  }
  if (knownOnly) {
    return "";
  }
  return `<span class="rg-ext-badge" data-file-ext="${escapeHtml(rawExt)}">${escapeHtml(rawExt)}</span>`;
}
