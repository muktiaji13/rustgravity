# RustGravity v0.3.0 — Universal Right Sidebar Viewer, Full Antigravity Feature Parity & Performance Spec

- **Date:** 2026-12-30
- **Status:** Approved (Approach A + Full Implementable Scope + Updates Menu + AI Conversation Titles + Google SEO)
- **Target Repo:** `/home/mukti/Projects/RustGravity` (`v0.2.8` -> `v0.3.0`)

---

## 1. Goals & Scope

Deliver Antigravity's clicked-item Right Sidebar experience and every implementable Antigravity Desktop / CLI (`agy`) workflow in RustGravity **without** sacrificing its low-RAM Tauri v2 + OS WebView architecture (~100–160 MB idle RSS, `~0%` idle CPU, small installers).

### Included Capabilities
1. **Universal Right Sidebar (`src/ui/right_panel.ts`, `src-tauri/src/media_viewer.rs`, `src-tauri/src/web_preview.rs`):**
   - **Drag-Resizable Width:** Persisted drawer width (`300px–780px`, default `400px`).
   - **Unified `Viewer` Tab + Back/Forward History:** Replaces narrow single-purpose preview slots so clicking `file://` links (with optional `#Lstart-end`), `@file` mentions, `Analyzed`/`Edited`/`Created`/`Listed` chat step paths, `Files` list entries, `Artifacts` items (including `brain/` `.tempmediaStorage/` & `scratch/` screenshots/videos), Skills, Rules, or Workflows opens cleanly inside the Right Sidebar:
     - **Markdown (`.md`, `.markdown`, `.mdx`):** Preview (sanitized Markdown + relative link interception) / Raw source toggle + line highlighting.
     - **Code / Text:** Line-numbered monospace viewer with `#Lstart-end` range highlighting, `@Mention`, and Copy.
     - **Images (`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.svg`, `.bmp`, `.ico`):** Zoom (`-` / `100%` / `Fit` / `+`) + dark/checker backdrop + Copy Path + Open Externally; SVG rendered via `<img>` or Raw XML toggle (no unsafe inline SVG DOM injection).
     - **Videos (`.mp4`, `.webm`, `.mov`, `.mkv`, `.m4v`, `.ogg`) & Audio (`.mp3`, `.wav`, `.ogg`, `.flac`):** Custom capability-tokenized `rgmedia://` protocol with HTTP `Range` (`206 Partial Content`) chunked streaming (max 1 MiB read per slice) + `<video controls>` / `<audio controls>` + friendly OS codec fallback card with **Open in System Player** if a platform lacks e.g. H.264 GStreamer plugins.
     - **PDF:** Sandbox-safe `<embed>`/`<iframe>` or fallback **Open Externally** button.
   - **Approach A On-Demand Native Child WebView (`Web` Tab via `tauri::Window::add_child`, `unstable` feature):**
     - Clicking `http(s)://` links (when `link_open_mode === "side-panel"`, default in Tauri runtime; `Ctrl/Cmd+Click` opens external browser) opens the `Web` tab and spawns a child `Webview` positioned inside `#right-web-stage` bounds (`spawn_blocking` off UI blocking paths to avoid WebView2 deadlocks).
     - Bypasses `X-Frame-Options` / `CSP frame-ancestors` limits of `<iframe>`.
     - URL bar (edit/submit), Back, Forward, Reload, Open in External Browser, Close (`webview.close()` destroys the native child WebView immediately when switching away or closing drawer so idle RAM drops back cleanly).
     - **Modal Z-Order Safety:** Automatically hides child WebView whenever Settings modal, Overview popover, Quick-Open (`Ctrl+P`), or dropdown menus cover the viewport, restoring on dismiss.
2. **Interactive Colored `Review` Diff & Git Actions (`workspace.rs`, `right_panel.ts`):**
   - Syntax-tinted `+`, `-`, `@@` diff lines, click `Edited`/`Created` in chat to jump straight to that file's diff or source, Stage / Unstage / Discard per file (`Stage All` / `Unstage All` / `Commit`), with canonical root path validation and `--` arg safety.
3. **Full Customizations: Skills Import/Create/Remove, Plugin Install/Validate/Uninstall, MCP Manager, Rules & Workflows (`antigravity_sync.rs`, `agy_cli.rs`, `settings_modal.ts`):**
   - **Skills:** Scan global `~/.gemini/config/skills/`, workspace `.agents/skills` / `.agent/skills`, plus Import from local folder / `SKILL.md` / `.zip` (Zip-Slip, symlink, entry-count & byte-limit validated in pure-Rust `zip` crate), Create New Skill modal, Remove user skill (Built-in protected), and click any skill in Settings to view `SKILL.md` in Right Sidebar.
   - **Plugins:** Install (`agy plugin install`), Validate (`agy plugin validate --json`), Uninstall (`agy plugin uninstall`), Enable/Disable.
   - **MCP Servers:** Scan `~/.gemini/config/mcp_config.json` & plugin MCPs + `agy mcp list`; UI form to Add (`stdio` / `http`), Enable/Disable, and Remove MCP servers.
   - **Rules & Workflows:** Scan `AGENTS.md` (global + workspace), `.agents/rules/*.md`, global/workspace workflows; click any Rule/Workflow to open in Right Sidebar `Viewer`.
4. **Workspace Quick-Open (`Ctrl+P`), In-Chat Search (`Ctrl+F`), Export `.md`, Fork Conversation, `--add-dir`, `--agent`, & Composer Image Attachments:**
   - `Ctrl+P` modal searches active project files & opens in Right Sidebar `Viewer`.
   - `Ctrl+F` floating bar finds/steps through matching turns in active conversation.
   - Conversation `...` menu adds **Export Markdown (`.md`)** and **Fork Conversation** (cloning transcript cleanly into a fresh conversation ready to continue).
   - `+` Add Context adds **Extra Context Folder (`--add-dir`)** and **Agent Selector (`--agent`)** persisted on `ConversationMeta`.
   - Composer supports **Paste / Drop / Pick Image** (`save_composer_image_attachment`), showing clickable thumbnail chips (click opens image in Right Sidebar `Viewer`) and attaching `@path` on dispatch.
5. **Settings -> Antigravity (`agy`) Check, Install & Update Manager + RustGravity Release Check:**
   - Inside Settings (`Application` & `About`): shows `agy` CLI version, daemon/server version mismatch warning, RustGravity app version, **Check for Updates** (checks `agy update` / `update_status.json` + latest GitHub release of `muktiaji13/rustgravity`), **Update `agy` CLI**, **Restart CLI Server**, and **Install `agy`** (if missing).
6. **AI-Generated Conversation Titles (Fixing Prompt-Echo):**
   - Stop overwriting `"New Conversation"` with `derive_auto_title(prompt)` permanently on Turn 1 submit (`title_source: "new" | "provisional" | "ai" | "user"`).
   - Update `merge_imported_state` to adopt non-prompt-matching AI titles written by `agy` in `conversation_summaries.db`.
   - If `conversation_summaries.db` still lacks an AI title after Turn 1 finishes (`SUCCESS`), run a background non-blocking lightweight `agy -p --no-server --disable-slash-commands --model gemini-4-hydrogen-low` title call and emit `ConversationUpdated` (falling back to clean summary only on error/offline, and never overriding user-renamed titles).
7. **Google SEO & Discoverability (`docs/`, `README.md`, GitHub Metadata):**
   - Keep and upgrade `docs/robots.txt`, `docs/sitemap.xml` (`2026-12-30`), `docs/index.html` (`meta robots`, updated `SoftwareApplication` + `FAQPage` JSON-LD, `v0.3.0` copy, new RAM benchmark table), `README.md`, and GitHub repo `description` / `homepageUrl` / `repositoryTopics`.
8. **Testing, Performance Audit & Measured RAM Comparison Table:**
   - Run all unit, integration (Vitest + Cargo), security (path traversal, Zip-Slip, `rgmedia` capability isolation, XSS), and live headless/GUI binary RSS/PSS benchmarks (measuring `rustgravity v0.3.0` idle, Viewer open, WebView child open vs Electron Antigravity) and document a verified RAM table in `README.md` and `docs/index.html`.
