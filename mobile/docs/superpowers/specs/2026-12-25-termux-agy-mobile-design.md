# TermuxAgy Mobile — Design Document

**Date:** 2026-12-25
**Target Repo Path:** `/home/mukti/Projects/TermuxAgyMobile`
**Target Device (Verified):** Android 14 (SDK 34), `arm64-v8a` (`Infinix_X6833B`), native Termux (`com.termux` 0.118.3) with `agy` (`wallentx/antigravity-cli-termux` v1.6.4 + `glibc`) already installed.

---

## 1. Intent & Why

Bring the **RustGravity** desktop workflow to Android as **TermuxAgy Mobile** (`com.mukutist.termuxagy`), a native Kotlin + Jetpack Compose app connected to the `agy` binary running inside Termux. Because `agy` executes inside Termux's native environment, the agent can run every CLI tool installed in Termux (`git`, `python`, `node`, `pkg`, etc.), reuse existing `~/.gemini` OAuth credentials, and update via `agy update` — while the Kotlin app provides a dark-themed mobile UI matching RustGravity and supports **concurrent multi-session multitasking** (switching between chats or minimizing the app while agent turns continue running in Termux).

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **Native RustGravity-style Mobile UI** using Jetpack Compose + Material 3 preserving RustGravity's dark color palette (`#050608` canvas, `#0B0C0F` topbar, `#0D0E12` drawer, `#111318` elevated cards, `#3B82F6` primary accent).
- **Zero extra Termux `pkg` dependencies** for the bridge: ship a compiled `aarch64-linux-android` Rust daemon (`termux-agy-bridge`) downloaded directly from the Android app over loopback (`127.0.0.1`) during 1-step setup.
- **Concurrent Multi-Session Multitasking (`agy acp --stdio` multiplexing):**
  - Keep active turns alive in Termux even when switching chat tabs or minimizing the Android app (e.g., switching to another app while waiting for a turn).
  - Buffer in-flight turn deltas/tools/permissions per `session_id` in the bridge so WebSocket reconnects or tab switches re-attach cleanly without cancelling running turns.
  - Show live `Running` / `Needs Approval` badges in the conversation drawer and alert banners/notifications when a background chat finishes or requests permission.
- **Full `agy acp` Control:**
  - Live streaming assistant responses, collapsible thinking blocks, and structured tool execution cards (`command`, args, output, exit/status).
  - **All 5 execution modes** (`Request Review`, `Accept Edits`, `Auto`, `Plan`, `Turbo`) tracked **per session**, including real-time interactive permission approval cards (`Allow Once` / `Allow Always` / `Deny`) in `Request Review`.
  - **Separated Model Family + Thinking Effort picker** (populated dynamically from ACP `configOptions`, with fallback to `agy models`).
  - Workspace folder browser (`$HOME` and `/sdcard` via bridge `/api/fs/list`), `@file` mentions, `/` slash commands (`available_commands_update`), image prompt attachments, conversation `list` / `resume` / `fork`, and Quota & Token Analytics (`agy usage` + `~/.gemini` stats).
- **1-Tap Auto-Reconnect & Wake:** Launch/wake the Termux bridge via `com.termux.RUN_COMMAND` Intent once `allow-external-apps = true` is configured, plus an optional Foreground Keep-Alive notification so Android alerts the user when a turn finishes or requests approval in the background.

### Non-Goals (v0.1.0)
- Bundling `agy.va39` + `glibc` inside the APK (standalone no-Termux mode was rejected due to >130 MB APK size, Android 14 W^X restrictions, DNS shim complexity, and lack of Termux tools).
- Embedding a full interactive VT100/xterm terminal emulator inside the Android app (commands run through `agy`'s Termux tools and render as structured cards; users can tap a quick "Open Termux" button for raw shell).
- Syncing with remote desktop RustGravity sessions over Tailscale/WAN in v0.1.0.

### Anti-Goals
- Never bind the bridge daemon to `0.0.0.0` — strictly `127.0.0.1` only.
- Never allow unauthenticated HTTP/WebSocket control of `agy` or filesystem browsing.
- Never log Bearer tokens or `~/.gemini` OAuth tokens to `logcat` or stderr.
- Never call ACP `session/load` on a session already active in memory (that cancels the running turn); always re-attach to the live in-memory session buffer instead.

---

## 3. Approaches Considered

1. **Selected — Loopback Rust Daemon (`127.0.0.1:49220`) multiplexing `agy acp --stdio` + Jetpack Compose Native Client**
   - *Why:* `agy acp --stdio` natively supports multiple concurrent sessions inside a single process (conserving RAM on Android compared to `--process-per-session`), exposes `models` + `thought_level` + `modes`, supports `session/list`/`load`/`fork`, supports `image` attachments, and supports interactive `session/request_permission` callbacks needed for `Request Review`. Compiling the bridge in Rust for `aarch64-linux-android` needs zero extra `pkg install` in Termux.
   - *Trade-off:* Requires a one-time single-command copy/paste in Termux to install `~/.termux-agy/` and enable `allow-external-apps = true`.

2. **Rejected — Stateless `com.termux.RUN_COMMAND` per prompt calling `agy -p --output-format stream-json`**
   - *Why rejected:* Cold-starts `agy` on every message, cannot multiplex background turns when switching tabs/apps, and cannot pause for interactive `Request Review` approval.

3. **Rejected — Android `WebView` pointing at `agy --hub --hub-port 4400`**
   - *Why rejected:* Desktop web layout inside a WebView; misses native Compose UX, file/image pickers, model/effort bottom sheets, Android notifications, and Termux wake integration.

---

## 4. Technical Architecture

```text
┌──────────────────────────────────────────────────────────┐
│  Android App: TermuxAgy Mobile (Kotlin + Compose)        │
│  com.mukutist.termuxagy (minSdk 26, targetSdk 35)        │
│                                                          │
│  - Per-Session ViewModel State Map + Drawer Badges       │
│  - Optional Foreground Keep-Alive + Turn/Approval Alerts │
│  - SetupHttpServer (127.0.0.1:49219) -> /install.sh,/bin │
│  - TermuxIntentLauncher (RUN_COMMAND background wake)    │
│  - OkHttp + WebSocket BridgeClient (Bearer 256-bit auth) │
└──────────────────────────┬──────────────────▲────────────┘
                           │ Setup (1x)       │ HTTP + WS (127.0.0.1:49220)
                           ▼                  ▼
┌──────────────────────────────────────────────────────────┐
│  Termux (com.termux UID)                                 │
│  ~/.termux-agy/termux-agy-bridge (Rust, aarch64-android) │
│  - Single multiplexed `agy acp --stdio` child process    │
│  - Per-session TurnBuffer, Mode/Turbo state, Perm queue  │
│  - `session.attach` replays buffered turns on reconnect  │
│  - Serves /api/status, /models, /usage, /fs/list, /ws    │
└──────────────────────────┬───────────────────────────────┘
                           │ stdin/stdout JSON-RPC
                           ▼
      /data/data/com.termux/files/usr/bin/agy
      (full access to Termux pkg tools & ~/.gemini)
```

### 4.1 One-Step Setup & Zero-Typing Pairing Flow
1. On first launch (or when `127.0.0.1:49220/health` is unreachable and no Termux `RUN_COMMAND` works yet):
   - Kotlin generates (or reuses saved) a 32-byte random hex `pairingToken` in app `SharedPreferences` (`MODE_PRIVATE`).
   - Kotlin binds an ephemeral HTTP server on `127.0.0.1:49219` serving:
     - `GET /install.sh` (`sh` script embedding `pairingToken` and `/bridge` URL)
     - `GET /bridge` (streams APK asset `assets/bin/arm64-v8a/termux-agy-bridge`)
   - UI shows a single copyable command + **"Copy & Open Termux"** button:
     ```sh
     curl -fsSL http://127.0.0.1:49219/install.sh | sh
     ```
2. `/install.sh` runs in Termux:
   - Creates `~/.termux-agy/`, downloads `/bridge` to `~/.termux-agy/termux-agy-bridge`, `chmod 700`.
   - Writes `pairingToken` (`chmod 600`) to `~/.termux-agy/token`.
   - Writes `~/.termux-agy/start.sh` (cleans stale PID via `~/.termux-agy/bridge.pid`, optionally calls `termux-wake-lock` if available, starts daemon in background writing `~/.termux-agy/bridge.log`).
   - Appends `allow-external-apps = true` to `~/.termux/termux.properties` if absent and calls `termux-reload-settings || true`.
   - Starts `~/.termux-agy/start.sh`.
3. Meanwhile, Kotlin polls `GET http://127.0.0.1:49220/health` every 1s; as soon as `/api/status` succeeds with the Bearer token, onboarding closes and opens chat.
4. On future app opens, if `127.0.0.1:49220` is asleep, Kotlin requests `com.termux.permission.RUN_COMMAND` and dispatches `com.termux.RUN_COMMAND` (`BACKGROUND = true`) executing `~/.termux-agy/start.sh` (with a fallback copy-command banner if the ROM blocks background service starts).

### 4.2 Bridge Daemon (`daemon/termux-agy-bridge`)
- **Language & Build:** Rust (`edition = "2021"`), cross-compiled to `aarch64-linux-android` (API 24+ via Android NDK linker, zero extra Termux runtime packages) using `tokio`, `axum` (HTTP + WS), `serde`, `serde_json`, `uuid`.
- **Builder Calls (Explicit):**
  - **Single multiplexed `agy acp --stdio` child process** (without `--process-per-session`) so concurrent chats share one runtime and stay within phone RAM limits.
  - **Per-session bounded turn buffer:** Store current/recent turn timeline + deltas up to a 2,000-event cap per active session in memory so switching tabs or resuming after backgrounding replays everything instantaneously.
- **Auth & Security:**
  - `GET /health` -> `200 OK` `{ "ok": true, "bridge_version": "0.1.0" }` (minimal, no sensitive metadata).
  - All `/api/*` and `/ws` routes require `Authorization: Bearer <token>` (or `?token=` during `/ws` handshake; constant-time comparison against `~/.termux-agy/token`).
- **Per-Session ACP Multiplexing & Lifecycle:**
  - Runs `initialize` -> `authenticate` (`methodId: "oauth-personal"`) on ACP startup; if unauthenticated, emits `auth_required` instructing user to run `agy login` in Termux.
  - Maintains `HashMap<String, LiveSession>` keyed by `session_id`:
    - `cwd`, `status` (`idle | running | waiting_permission`), `model_id`, `thought_level`, `execution_mode` (`request_review | accept_edits | auto | plan | turbo`),
    - `turn_events: VecDeque<BridgeEvent>` (current/last turn replay buffer for seamless reconnect),
    - `pending_permissions: HashMap<String, PendingPermission>` (never auto-approved if client disconnects in `Request Review`; held safely until user responds).
  - **`session.attach` / live routing:** If client switches to or reconnects for a `session_id` already in `LiveSession`, bridge replays its buffered turn + pending permissions without calling ACP `session/load`. Only cold sessions on disk invoke ACP `session/load`.
  - **`Turbo` mode per session:** Bridge sets ACP mode to `auto` AND, only for sessions currently flagged `execution_mode == Turbo`, auto-replies to `session/request_permission` callbacks with the allow option. Switching modes mid-session is instant without restarting `agy`.
- **REST Endpoints:**
  - `GET /api/status` -> `{ agy_version, bridge_version, auth_tier, acp_ready, home_dir, active_sessions: [{ session_id, cwd, title, status, pending_permission_count, model_id, execution_mode }] }`
  - `GET /api/models` -> separated families & thinking levels (from ACP `configOptions`, merged with `agy models` fallback).
  - `GET /api/usage` -> parses `agy usage` quota buckets (`Gemini Models`, `Claude and GPT models`, 5h & Weekly % + reset timestamps) + scans `~/.gemini` transcript stats (Last 24h & All-Time, top models).
  - `GET /api/fs/list?path=...` -> safe directory listing restricted to canonical paths inside `$HOME` or `/sdcard` / `/storage/emulated/0`.
  - `GET /api/sessions?cwd=...` -> proxies ACP `session/list` merged with live `active_sessions` badges (`running`, `waiting_permission`, `idle`).
- **WebSocket (`/ws`) Protocol (Every Event Scoped by `session_id`):**
  - **Client -> Bridge:**
    - `session.new` `{ client_req_id, cwd, model?, thought_level?, execution_mode? }`
    - `session.attach` `{ session_id }`
    - `session.load` `{ session_id, cwd }` *(cold disk resume only; bridge transparently treats live IDs as attach)*
    - `session.fork` `{ session_id, cwd }`
    - `session.prompt` `{ session_id, text, images?: [{ mime_type, base64 }] }`
    - `session.cancel` `{ session_id }`
    - `session.config` `{ session_id, model_family?, thought_level?, execution_mode? }`
    - `permission.reply` `{ session_id, request_id, option_id }`
  - **Bridge -> Client:**
    - `session.ready` `{ session_id, client_req_id?, cwd, models, config_options, execution_mode, commands, status }`
    - `session.replay` `{ session_id, events: [...], pending_permissions: [...] }`
    - `step.delta` `{ session_id, turn_id, text_delta?, thought_delta? }`
    - `step.tool` `{ session_id, turn_id, tool_call_id, title, kind, status, raw_input?, content?, raw_output? }`
    - `permission.request` `{ session_id, request_id, title, description, tool_name?, command?, options: [{ option_id, name, kind }] }`
    - `usage.update` `{ session_id, used_tokens, context_limit }`
    - `turn.done` `{ session_id, turn_id, stop_reason, turn_usage? }`
    - `bridge.error` `{ session_id?, code, message, recoverable }`

---

## 5. Mobile UI Design (Jetpack Compose — RustGravity Mobile)

### Color & Surface Tokens (Preserved from `RustGravity`)
- `BgCanvas = #050608`
- `BgTopBar = #0B0C0F`
- `BgSidebar = #0D0E12`
- `BgElevated = #111318`
- `BgPill = #1A1D24`
- `BorderSubtle = #1A1C23`, `BorderCard = #1E222A`, `BorderComposer = #262932`
- `TextPrimary = #E8EAED`, `TextSecondary = #C4C7CC`, `TextMuted = #7C828D`, `TextCode = #8AB4F8`
- `AccentBlue = #3B82F6`, `AccentGreen = #22C55E`, `AccentAmber = #F59E0B`, `AccentRed = #EF4444`

### Screens & Components
1. **Top App Bar (`BgTopBar`):**
   - Left: Hamburger icon opens Left Navigation Drawer (with badge dot if any background session is `waiting_permission`).
   - Center: Active Conversation Title + workspace basename (`~/Projects/AppGw`) + running spinner if current session turn is active.
   - Right: Bridge Connection Pill (`● Online` / `● Reconnecting`) + Inspector icon (`Overview & Context` sheet).
2. **Background Alert Banner (Inside Chat Screen):**
   - If a **non-active background session** raises `permission.request`, show a compact amber top banner (`"[Session Name] butuh approval — Buka"`) so the user can jump straight to that tab in 1 tap.
   - Optional Foreground Keep-Alive Service toggles a silent ongoing status notification while any turn is running, posting an alert notification on `permission.request` or `turn.done` when the user minimizes the app (e.g., scrolling YouTube Shorts).
3. **Left Navigation Drawer (`BgSidebar`):**
   - Header: **TermuxAgy Mobile** + `+ New Chat` button.
   - **Workspace Selector card:** Shows active Termux path; tap opens Folder Browser modal (`$HOME` / `/sdcard`).
   - Search filter + recent sessions list with **live multitasking badges** (`● Running` animated blue dot, `! Approval` amber pill, `Idle`), tap to switch/attach seamlessly without interrupting other active sessions, long-press to **Fork Conversation**.
   - Footer: Quota quick pill + **Settings & Quota Modal** button.
4. **Main Chat Canvas (`BgCanvas`):**
   - Empty state: Quick prompt chips + active workspace badge.
   - Message stream (`LazyColumn` per session in ViewModel cache):
     - User bubble (with optional attached image thumbnail).
     - Collapsible **Thinking** accordion.
     - **Tool Execution Cards** (`BgElevated` + `BorderCard`): icon by tool kind, command/file summary, expandable stdout/diff block (`BgCode = #0F1116`) with 1-tap Copy.
     - **Interactive Permission Card** (`Request Review`): highlighted amber border `#F59E0B`, exact command/path preview, 3 clear action buttons (`Allow Once`, `Allow Always`, `Deny`).
     - Assistant Markdown response: headings, bold/italic, bullet lists, clickable URLs, and fenced code blocks with language header + Copy button.
5. **Bottom Composer (`BgElevated`):**
   - Top row: **Model + Effort Pill** (BottomSheet separating **Model Family** + **Thinking Effort** `Low/Medium/High/XHigh`) + **Mode Pill** (`Request Review | Accept Edits | Auto | Plan | Turbo`, tracked per session).
   - `+` button (`PhotoPicker` image attachment or `@file` workspace picker) + `/` button (Slash command autocomplete from ACP `available_commands_update`).
   - Multi-line input + Send / Stop (`Cancel Turn`) button.
6. **Inspector Sheet (`Overview`) & Settings / Token Analytics Modal:**
   - Context meter (`used / 1,048,576` tokens), active background sessions list, tool history.
   - Termux Bridge controls (Wake via `RUN_COMMAND`, Keep-Alive Notification toggle, Copy manual start command).
   - Google AI Tier + Quota bars (`Gemini Models`, `Claude and GPT models`) + Token Analytics table (`Last 24h`, `All-Time`, Top Models).

---

## 6. Host Build Toolchain & Verification Plan

### Host Prerequisites to Install (`download aja` approved)
- `openjdk-17-jdk` via `apt`
- Android SDK `commandlinetools-linux` installed to `/home/mukti/.android-sdk` with `platform-tools`, `platforms;android-35`, `build-tools;35.0.0`, `ndk;26.1.10909125`
- `rustup target add aarch64-linux-android`
- Project created at `/home/mukti/Projects/TermuxAgyMobile` (mirroring Gradle `8.11.1`, AGP `8.7.3`, Kotlin `2.0.21`, Compose BOM `2024.12.01`).

### Verification Strategy
1. **Rust Bridge Unit Tests (`cargo test`):** auth middleware, `fs/list` path-traversal guard outside `$HOME` & `/sdcard`, `agy usage` parser, concurrent `LiveSession` turn buffering & `session.attach` replay without calling `session/load`, per-session `Turbo` permission auto-responder.
2. **Rust Cross-Compile (`cargo build --target aarch64-linux-android --release`):** verify `file` reports `ARM aarch64` ELF linked only against Android Bionic.
3. **Android Unit Tests (`./gradlew testDebugUnitTest`):** `session_id`-scoped WebSocket reducer, background permission banner routing, model/effort grouping.
4. **APK Build & Live Device Verification (`Infinix_X6833B`):** `./gradlew assembleDebug assembleRelease`, install via `adb install -r`, launch app, complete 1-tap Termux pairing, run concurrent turns across 2 sessions, verify `Request Review` interactive approval and app switch/resume resilience!

---

## 7. Open Decisions Left to Builder
- Exact Rust HTTP/WebSocket crate versions compatible with `aarch64-linux-android` NDK (e.g., `axum 0.7` + `tokio 1`).
- Lightweight custom Compose Markdown + fenced code parser vs compact library keeping APK <15 MB.
- Gradle Kotlin DSL layout inside `/home/mukti/Projects/TermuxAgyMobile`.
