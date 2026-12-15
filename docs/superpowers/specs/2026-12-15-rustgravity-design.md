# RustGravity v1 Design Specification

- **Status:** Approved (Scoped to Core Practical MVP)
- **Author:** Mukti & Antigravity
- **Date:** 2026-12-15
- **Repository:** `git@github.com:muktiaji13/rustgravity.git`
- **Target Platforms:** Linux (`x86_64`) and Windows 10/11 (`x86_64`)

---

## 1. Intent and Why

The official Antigravity 2.0 desktop application runs on Electron and routinely consumes over 1 GB of RAM and noticeable background CPU on entry-level hardware such as the operator's Intel Celeron N4020 (2 cores @ 1.10 GHz, 7.6 GiB RAM, Intel UHD Graphics 600).

**RustGravity** (*by Mukti — Unofficial Desktop UI for Google Antigravity CLI*) is a lightweight, native-feeling desktop graphical client that replicates the visual layout, dark matte aesthetic, and day-to-day chat + project management workflow of Antigravity 2.0 while delegating all AI agent execution, tools, authentication, and remote control to Google's official Antigravity CLI (`agy`).

RustGravity serves two immediate needs:
1. A fast daily-driver Antigravity desktop client for both **Linux** (Nyarch Linux, BANYUX OS, and future **MuktOS**) and **Windows**, targeting ~100–160 MB total UI memory and ~0% idle CPU.
2. The first flagship desktop application built ahead of **MuktOS**, keeping heavy build caches and session data off the operator's space-constrained SSD.

**Ownership & Attribution Boundary:** Only the frontend/client shell (`RustGravity`) is authored and owned by Mukti. All AI models, agent runtime behavior, authentication, quota, and Remote Control infrastructure remain Google Antigravity (`agy`). The UI (`Settings -> About` and repository `README.md`) must explicitly state that RustGravity is an unofficial third-party frontend for Google's `agy` CLI.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals (v1)
1. **Visual Fidelity to Antigravity 2.0 Reference UI:** Match the dark matte layout and interaction flow shown in the operator's reference screenshots (`/mnt/hdd/home/mukti/Pictures/Screenshot_2026-12-15_17-35-58.png` and `Screenshot_2026-12-15_17-36-09.png`):
   - Top bar with menu actions (`RustGravity`, `Workspace`, `View`, `Window`), sidebar/navigation controls (`◧`, `←`, `→`, `🔍`), `<Project> / <Conversation>` breadcrumb, and right-side auxiliary toggles (`⋮`, `▤`, `◨`).
   - Left sidebar with `+ New Conversation`, `Automations`, `Customizations`, `Pinned Conversations` (with relative timestamps and project folder badges), and `Projects` tree (filter `≡`, add project folder `📁+`, grouped conversations with active highlight), plus bottom `⚙️ Settings`.
   - Centered dark chat canvas with left-edge turn navigation dots, clean Markdown typography, inline code pills, dark code blocks (`language` header + `@` quote-to-input + `❐` copy), collapsible Thinking blocks, structured Tool Call cards, message action row (`Copy`, relative timestamp), and inline Permission Action cards when an action is blocked in `Request Review` mode.
   - Floating bottom pill composer with multi-line auto-resize input, `+` file/context attachment button, `@` workspace file autocomplete popover, `/` slash-command menu, combined **Model + Effort** dropdown (`Gemini 4 Carbon High v`), **Execution/Permission Mode** dropdown (`🛡️ Request Review`, `Accept Edits`, `Plan`, `Turbo`), message queueing while a turn is running, and circular blue Send (`→`) / Stop (`■`) button.
   - Settings modal overlay (`General`, `Application`, `Appearance`, `Shortcuts`, `Models`, `Remote Control & Storage`, `Projects`, `Not In Project -> Conversations`, and `About` / account status footer).
2. **Real `agy` CLI Integration:** Drive multi-turn conversations via `agy --input-format stream-json --output-format stream-json`, model discovery via `agy models`, quota checks via `agy usage`, Remote Control daemon/session management via `agy remote-control start|status|stop` and `--remote-control`, customization discovery (`~/.gemini/config` + `agy mcp list` + `agy plugin list`), and conversation storage maintenance via `agy conversations list|clean|compact`.
3. **Instant Local Navigation & Offline Transcript Cache:** Store project metadata, pinned state, and rendered conversation transcripts locally on disk so clicking between conversations or projects renders in `< 16 ms` without spawning `agy` until the user sends a prompt.
4. **Cross-Platform Linux & Windows Support:** Clean OS abstraction in Rust for `agy` binary discovery, process lifecycle/termination, path normalization, and CI build packaging for both Linux (`x86_64`) and Windows (`x86_64`).
5. **HDD-First Storage Layout:** Keep workspace source, Cargo `target/`, `node_modules/`, and RustGravity / `agy` session storage on the 429 GB free HDD (`/mnt/hdd`) rather than the 27 GB free SSD (`/`).

### Non-Goals (v1 MVP Scope)
- **Focus on Essential, Reliable Core Features Only:** Per operator guidance, v1 prioritizes the core daily workflow (Projects + Pinned/Grouped Conversations, Chat Streaming + Tool/Permission Cards, Model/Effort & Mode selectors, `@` & `/` popovers, lazy Git Diff drawer, Remote Control & Settings modal) and defers secondary views (`Automations` page, `Customizations` browser page, conversation `←/→` history stack, and automated CLI folder migration wizards).
- **No Full IDE / Multi-Tab Code Editor:** RustGravity v1 focuses on chat and project orchestration, not replacing VS Code or Antigravity IDE. (A lightweight read-only right drawer for *Files Changed / Git Diff* is included, lazy-loaded on toggle).
- **No Custom Agent Engine:** RustGravity does not call raw LLM HTTP APIs directly or reimplement `agy` tools.
- **No Gemini Live Voice Mode:** Because `agy` headless `stream-json` does not expose bidirectional Gemini Live voice streaming, the Voice section in Settings is omitted rather than shipping dead controls.

### Anti-Goals (Failure Conditions Even If Functional)
- Filling up the operator's 27 GB remaining SSD space or `3.8 GB` `/tmp` `tmpfs` during development, builds, or daily chat usage.
- Consuming > 0.5% idle CPU on a dual-core Celeron N4020 (e.g., via CSS `backdrop-filter: blur()`, infinite animations while idle, background polling timers, or full-chat Markdown re-parsing on every token delta).
- Presenting Google's Antigravity backend as Mukti's proprietary AI engine.

---

## 3. Constraints

1. **Hardware Baseline:** Intel Celeron N4020 (2C/2T @ 1.10 GHz), 7.6 GiB RAM, 512 MiB swap, Intel UHD Graphics 600.
   - Target idle memory: ~100–160 MB RSS (single OS WebView + lightweight Rust core).
   - Target idle CPU: `0.0%` (`0` timers firing when no turn is active and Settings/Remote status is not open).
2. **Host Environment & Filesystem:**
   - Development runs inside Nyarch Linux (`rustc 1.99.1`, `cargo 1.99.1`, `node v26.13.1`, `npm 12.2.3`, `webkit2gtk-4.1 2.54.3-1`) mounted on SSD `/` (`27 GB` free), with `/tmp` on `3.8 GB` `tmpfs` and HDD `/dev/sda2` (`BANYUX OS` Ubuntu 24.04 installation, `429 GB` free) mounted at `/mnt/hdd`.
   - Repository location: `/mnt/hdd/home/mukti/Projects/RustGravity`, symlinked at `/home/mukti/Projects/RustGravity`.
   - Build artifacts: `CARGO_TARGET_DIR` and temporary build directories (`TMPDIR`) during builds must resolve to `/mnt/hdd/home/mukti/.cache/rustgravity-build` so neither `/` nor `/tmp` (`tmpfs`) overflows.
   - App & CLI data directory default on this machine: `/mnt/hdd/home/mukti/.local/share/rustgravity` (configurable in `Settings -> Storage`; falls back to standard OS XDG data dir / Windows `%LOCALAPPDATA%\RustGravity` on other machines when `/mnt/hdd` is absent).
   - Optional 1-click / scripted symlink helper for `~/.gemini/antigravity-cli -> /mnt/hdd/home/mukti/.local/share/rustgravity/antigravity-cli` (preserving existing contents safely before symlinking) so `agy`'s `conversations/` and `brain/` directories also reside on HDD.
3. **Dual-Distro Linux Portability Note (Builder Call):**
   - Binaries compiled directly on Nyarch (Arch Linux) link against Arch's newer `glibc` and run inside Nyarch; for running natively on BANYUX OS (Ubuntu 24.04) and Windows 10/11, the repository includes a GitHub Actions release workflow building Ubuntu 24.04 `.deb`/AppImage and Windows `.exe`/NSIS installers alongside local native builds.
4. **Security Inside WebView:**
   - All rendered Markdown, tool arguments/outputs, and file diffs must pass through strict HTML sanitization before DOM insertion; external `http(s)://` links open in the OS default browser, never navigating the Tauri window itself.

---

## 4. Approaches Considered

### Approach 1: Tauri v2 (Rust Core + OS Native WebView + Zero-Framework Vanilla TS/CSS) — **Selected**
- **How it works:** Rust (`tauri` v2 + `tokio`) manages `agy` child processes, NDJSON stream parsing, workspace indexing, git diff inspection, and local transcript persistence. The UI runs in the OS WebView (`webkit2gtk-4.1` on Linux, built-in Edge WebView2 on Windows 10/11) using plain TypeScript and lightweight CSS without React/Electron.
- **Tradeoffs:** Uses ~100–160 MB RAM (slightly higher than pure native widget toolkits, but ~6–10x lighter than Electron's 1 GB+ footprint). In return, it achieves near-1:1 visual parity with Antigravity 2.0's layout, typography, Markdown/code rendering, and cross-platform Linux + Windows packaging with minimal UI friction.
- **Why selected:** Operator confirmed ~100–150 MB RAM is ideal compared to >1 GB in Electron, while prioritizing an authentic Antigravity UI look, low CPU usage, and Windows compatibility.

### Approach 2: Pure Rust Native GUI (`iced`) — **Rejected**
- **How it works:** 100% Rust GUI rendered via `wgpu`/software fallback with single-file Linux/Windows binaries.
- **Tradeoffs:** Lowest RAM (~35–60 MB), but building near-identical rich streaming Markdown, tables, selectable multi-block chat history, code syntax highlighting, and floating popovers (`@`, `/`, Settings modal) requires massive custom widget engineering and falls short of exact Antigravity visual parity.

### Approach 3: Rust + GTK4 (`gtk4-rs`) — **Rejected**
- **How it works:** Native GTK4 desktop app matching existing `banyux-control-center` and `banyux-terminal` crates.
- **Tradeoffs:** Great Linux integration and low RAM (~40–60 MB), but Windows packaging requires bundling dozens of MSYS2/GTK4 C runtime DLLs (~60–100 MB) and GTK4 `TextView`/widget composition is still rigid for Antigravity-style rich Markdown chat canvases.

---

## 5. Decided Architecture & Component Design

### 5.1 Process & Wire Protocol (`agy` CLI Integration)

Verified directly against `agy 1.5.22` (`~/.gemini/bin/agy`):

1. **Binary Discovery (`AgyLocator`):**
   - Precedence: explicit `agy_path` in RustGravity `settings.json` -> `agy` / `agy.exe` on `$PATH` -> `~/.gemini/bin/agy` (Linux/macOS) -> `%USERPROFILE%\.gemini\bin\agy.exe` (Windows).
   - Startup health check verifies the binary exists and reads `agy --version` lazily. If missing, displays a non-blocking setup card with official install commands (`install.sh` / `install.ps1`).

2. **Interactive Session Runner (`SessionManager`):**
   - Each active conversation spawns at most **one** warm `agy` process on first user prompt in that session, with `current_dir` set to the selected Project's root directory (or user home / scratch directory for `Not In Project` conversations):
     ```text
     agy --input-format stream-json --output-format stream-json \
         --model <model_id> --effort <low|medium|high|xhigh|max> \
         [--conversation <agy_conversation_id>] \
         [--mode <accept-edits|auto|plan>] \
         [--dangerously-skip-permissions] \
         [--sandbox] \
         [--remote-control] \
         [--add-dir <extra_dir>...]
     ```
   - **Mode Mapping (matching Reference Screenshots 1 & 2):**
     - `Request Review` -> default flags (no `--mode`, no `--dangerously-skip-permissions`).
     - `Accept Edits` -> `--mode accept-edits`.
     - `Plan` -> `--mode plan`.
     - `Turbo` (`🛡️ Turbo`) -> `--dangerously-skip-permissions` (with explicit confirmation badge in UI/Settings).
     - Optional `Sandbox` toggle in Settings (`--sandbox`).
   - **Sending Turns (`ChildStdin` kept open):**
     - Write one NDJSON line + `\n` and flush:
       ```json
       {"event":"user","message":{"content":"<prompt text with any @file expansions or attachments>"}}
       ```
     - Keep `ChildStdin` open after flushing! (Verified in spike: closing `stdin` on EOF immediately triggers `status: "ERROR", finished_reason: "interrupted"`).
   - **Receiving Events (`ChildStdout` line reader):**
     - `{"event":"init", "conversation_id":"...", "init":{"model":"...", "cwd":"...", "tools":[...], "permission_mode":"..."}}` -> binds local session record to `agy`'s `conversation_id`.
     - `{"event":"step_update", "step_update":{"conversation_id":"...", "step_index":N, "state":"ACTIVE|DONE|ERROR", "step_type":"user_input|agent_response|tool|...", "text_delta":"...", "thought_delta"?: "...", "tool_name"?: "...", "tool_info"?: {"name":"...", "parameters":{...}, "output"?: ..., "error"?: {...}}, "duration_seconds"?: ..., "usage"?: {...}}}` -> parsed tolerate-unknown-fields (`#[serde(flatten)]` extra map so undocumented or new fields like thinking/output deltas are captured rather than dropped).
     - `{"event":"result", "result":{"conversation_id":"...", "status":"SUCCESS|ERROR", "response":"...", "error"?: "...", "finished_reason"?: "...", "duration_seconds":..., "num_turns":..., "usage":{...}, "denied_actions"?: [{"action":"...", "display_name":"..."}]}}` -> marks turn complete, saves transcript to disk, and dequeues next queued message if `Queued messages = Queue`.
   - **Handling `Request Review` Denials Cleanly:**
     - Verified in spike: when `agy` runs in `Request Review` headless mode and hits an unsandboxed command, it emits a `step_update` `TOOL_ERROR` (`permission check failed...`) and `result.denied_actions`.
     - Whenever `denied_actions` is non-empty (or a permission `TOOL_ERROR` occurs), RustGravity renders an inline **Permission Review Card** right under the blocked tool step showing the exact attempted tool & parameters (e.g., `run_command: ls -A ...`) with buttons:
       - **Approve & Continue (`Accept Edits`)** / **Approve Command & Continue (`Turbo` for this turn)** -> respawns `agy --conversation <id>` for a continuation turn with the chosen elevated mode, then restores `Request Review` afterward if "for this turn only" was clicked!
       - **Keep Denied** -> leaves the session in `Request Review` without rerunning.
   - **Stopping / Cancelling a Turn & Process Idle Timeout:**
     - Clicking **Stop (`■`)** closes `ChildStdin` / sends graceful interrupt (`SIGINT` on Unix, process terminate on Windows) so `agy` stops immediately.
     - To keep RAM low on 8 GB machines: at most **1** warm `agy` background process is kept alive at a time (LRU = active conversation; switching to another conversation and sending a prompt cleanly closes the previous idle `agy` process, and any idle `agy` process auto-closes after 5 minutes of inactivity; resuming later simply passes `--conversation <id>`).

3. **Auxiliary `agy` Commands (On-Demand Only, Zero Polling):**
   - **Model Catalog:** `agy models` (strips ANSI spinner control characters on stdout/stderr, parses `<model_id> <Display Name>` lines, caches to `models_cache.json` so startup is instant, refreshes in background on demand). Splits family + effort tier cleanly so the composer pill can show `Gemini 4 Carbon` + `High` (or exact model IDs).
   - **Remote Control:**
     - Global daemon controls in Settings & Topbar indicator: `agy remote-control status`, `agy remote-control start`, `agy remote-control stop`.
     - Per-session toggle: passes `--remote-control` when launching `agy`.
   - **Quota / Usage:** `agy usage` invoked only when user opens `Settings -> Models / Usage`.
   - **Customizations View:** Reads `~/.gemini/config/skills/*/SKILL.md` frontmatter (`name`, `description`), plus on-demand `agy mcp list` and `agy plugin list`.
   - **Conversation Cleanup:** Wraps `agy conversations list`, `agy conversations compact`, and `agy conversations clean` in `Settings -> Storage`.

### 5.2 Local Storage Schema (On HDD / App Data Dir)

Stored under `<app_data_dir>/` (defaulting to `/mnt/hdd/home/mukti/.local/share/rustgravity` when `/mnt/hdd/home/mukti` exists and is writable, else OS standard app data dir):

- `settings.json`:
  - `agy_path`, `data_dir`, `default_model` (e.g. `gemini-4-carbon-high`), `default_mode` (`request-review` | `accept-edits` | `plan` | `turbo`), `sandbox_enabled` (`bool`), `remote_control_on_session` (`bool`), `interface_layout` (`software-engineering` | `knowledge-work`), `queue_mode` (`queue` | `immediate`), `send_key` (`enter` | `ctrl-enter`), `theme` (`antigravity-dark`, optional `light`).
- `projects.json`:
  - Ordered list of registered workspace directories (`id`, `name`, `path`, `created_at`, `default_mode_override?`).
- `conversations_index.json`:
  - Metadata for all conversations (`local_id`, `agy_conversation_id?`, `project_id?`, `title`, `pinned: bool`, `created_at`, `updated_at`, `model`, `mode`, `last_usage`).
- `transcripts/<local_id>.json`:
  - Array of turns (user message, attachments/mentions, ordered steps: thinking blocks, tool calls with parameters/state/duration/errors, assistant Markdown response, token usage, timestamps).

All JSON writes use atomic write-to-temp-and-rename within `<app_data_dir>` so power loss never corrupts conversation history.

### 5.3 UI Architecture & Visual Design (Matching Screenshots 1 & 2)

Built with **Vanilla TypeScript + modular CSS** (bundled with Vite into static assets loaded by Tauri v2, zero React/Vue runtime):

1. **Color & Visual Tokens (Extracted from Reference Screenshots):**
   - App frame / Topbar: `#0b0c0f`
   - Left Sidebar: `#0d0e12` (`260px` collapsible, `1px solid #1a1c23` divider)
   - Active Sidebar Pill / `+ New Conversation` Button: `#1a1d24` hover `#222630`, text `#f1f3f5`
   - Center Chat Canvas: `#050608` (centered content column `max-width: 780px`)
   - Code Block Surface: `#0f1116` with `1px solid #1e222a` border, header `#14171e`, inline code pill `#161922` text `#8ab4f8`
   - Floating Bottom Composer Pill: `#111318`, `border: 1px solid #262932`, `border-radius: 20px`, Send Circle `#3b82f6` (`#ef4444` / `#374151` Stop square while active)
   - Settings Modal: `#111216` content pane + `#17181d` modal left nav (`840px × 580px`, `border-radius: 14px`, solid dim backdrop `rgba(0, 0, 0, 0.65)` — **zero `backdrop-filter: blur()`**).

2. **CPU-Saving Rendering Rules (Mandatory for Celeron N4020):**
   - **Frame-Batched Streaming:** Rust emits Tauri IPC events as lines arrive, or batches rapid deltas; the frontend buffers incoming `text_delta` strings and flushes DOM updates at most once per `requestAnimationFrame` (~30–60 fps max while actively streaming, `0` work when idle) — and **only** re-renders the single active streaming step node, never completed earlier turns.
   - **Zero Idle Animations:** Active step indicator uses a lightweight CSS opacity step or static status dot; once a turn finishes, zero CSS animations or `setInterval` timers remain active. *(Relative timestamps like `23m` update lazily on conversation switch/turn end, not via per-second timers).*
   - **Lazy Right Drawer (`▤` / `◨`):** Closed by default in *Knowledge Work* layout and toggleable in *Software Engineering* layout. Only queries `git status --porcelain` / `git diff` via Rust command when opened or refreshed by user/turn completion.

3. **Key User Workflows Covered:**
   - **Add & Switch Project:** Click `📁+` in `Projects` header -> native OS folder picker -> adds project to sidebar -> clicking `+ New Conversation` creates a chat scoped to that project's `cwd`.
   - **Pin / Rename / Delete Conversation:** Context menu (`⋮` or right-click) on any conversation item moves it to/from `Pinned Conversations`, renames its local title, or deletes local transcript (+ optional `agy conversations clean <id>`).
   - **`@` File Mention & `/` Slash Commands:** Typing `@` in the composer queries a fast bounded Rust directory walker (respecting `.gitignore`, capped at 2,000 files, off-thread) to insert `@relative/path`; typing `/` at prompt start opens a popover of `agy` slash commands (`/compact`, `/plan`, `/boost`, `/browser`, `/clear`, plus discovered user skills).
   - **Message Queueing:** When a turn is active and `Queued messages = Queue` (Screenshot 2), pressing Send adds the follow-up message to a visible queue bar above the composer (editable/cancellable) and dispatches it automatically upon `result`; if `Send Immediately`, interrupts or queues per user setting.

---

## 6. What Is Left to the Builder

The following implementation details do not alter user-visible behavior and are delegated to the implementation plan / builder:
- Exact internal Rust module layout inside `src-tauri/src/` and TypeScript module breakdown inside `src/`.
- Exact choice of lightweight Markdown parser + code syntax highlighter + HTML sanitizer packages (provided total bundled frontend JS stays `< 250 KB` gzipped and contains no heavy WASM/Monaco editor payload).
- Exact SVG icon set (clean inline Lucide/Feather-style monochrome SVGs matching Antigravity 2.0's minimal icons).
- Exact unit/integration test harness wiring (Rust unit tests with mock `agy` NDJSON script + frontend state/sanitizer tests via Vitest).
