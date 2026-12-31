# RustGravity Mobile (TermuxAgy) — Comprehensive Security Audit, Bug Fixes, Skills Engine & v0.2.8 UI Parity Design

**Date:** 2026-12-30
**Target Repo Path:** `/home/mukti/Projects/TermuxAgyMobile` (promoting `.worktrees/termux-agy-mobile` `feat/termux-agy-mobile` cleanly onto `main` as `v0.3.0`)
**Reference Desktop Implementation:** `/home/mukti/Projects/RustGravity` (`v0.2.8`)
**Runtime Architecture:** Android Kotlin + Jetpack Compose (`com.mukutist.termuxagy`) <-> Loopback `127.0.0.1:49220` Rust Daemon (`termux-agy-bridge` `0.3.0`) running inside native Termux (`com.termux`) <-> `agy acp --stdio` (Google Antigravity OAuth account + `~/.gemini` storage)

---

## 1. Intent & Why

Bring **RustGravity v0.2.8** completely to Android by evolving the working **TermuxAgy Mobile** codebase (`feat/termux-agy-mobile`) onto `main`, rebranded visually as **RustGravity Mobile**, while preserving local execution inside Termux and Google Antigravity OAuth authentication (`agy login` / `~/.gemini`).

Specifically, this milestone solves three gaps identified by the user and by white-box security + bug analysis:
1. **Full Skills Support & Easy Skill Installation on Android/Termux:** Enable users to invoke skills identically to Linux/Windows (`/` autocomplete anywhere in a prompt, blue `/skill` tokens/pills, `[skill](slashCommand;skill)` copy serialization, tap-to-preview `SKILL.md`, Settings -> Skills/Plugins/Rules management) **plus** one-tap **Import / Install Skill** directly from the Android UI (local `.zip` / `SKILL.md` upload from phone storage, Termux/`/sdcard` folder/archive import, or HTTPS GitHub/raw `SKILL.md` install) without manual CLI gymnastics.
2. **RustGravity Desktop v0.2.8 UX Parity:** Unify scattered tool/thought cards into a single collapsible **`Worked for Xm Ys`** timeline group per turn segment, add separated prompt **Queue** (edit/trash) + **Undo** + **Error Retry Card** above the composer (`!`, error log, `Copy log`, `Retry`), `UpdateSteps` checklist progress, Workspace-grouped conversation drawer with unread/running indicators, and full Settings tabs.
3. **Comprehensive Security & Functional Bug Remediation (`/application-security-testing`):** Fix every proven vulnerability and functional bug across the Android app and Rust bridge daemon before building and releasing `v0.3.0`.

---

## 2. Security & Bug Audit Summary (`/application-security-testing`)

### Audit Scope & Coverage Disclosure
- **Assets Mapped:** Rust loopback ACP bridge (`daemon/termux-agy-bridge/`), Android Kotlin/Compose client (`app/src/`), loopback HTTP pairing server (`SetupHttpServer.kt`), Termux Intent launcher (`TermuxIntentLauncher.kt`), and live `agy v1.6.5 acp --stdio` protocol behavior.
- **Coverage Note:** Automated dynamic Strix sandbox scanning could not execute because `strix` CLI is not installed and Docker daemon (`/var/run/docker.sock`) is unavailable on this host. Every finding below was verified directly via complete white-box source audit and live `agy acp --stdio` protocol probing (plus existing Rust & Gradle unit test execution: 13/13 Rust tests pass; Gradle unit tests pass). Every vulnerability will be pinned with reproducible exploit tests (TDD Red -> Green).

### Proven Vulnerabilities & Attack Surfaces to Remediate
1. **HIGH — `Auto` Mode Permission Filter Bypass & Dotfile Overwrite (`daemon/termux-agy-bridge/src/acp.rs:1572-1634`)**
   - `is_safe_auto_permission` checks literal substrings (`"rm "`, `"sudo "`, etc.) and blanket-allows all `"edit"`, `"write"`, `"fetch"`, and `"other"` tool calls. Shell metacharacters (`$(...)`, backticks, `;`, `&&`, `||`, `\nrm`, `/bin/rm`, `env rm`, `python -c ...rmtree...`, redirects `> ~/.termux-agy/token`) bypass the filter, and `"edit"`/`"write"` can silently overwrite `~/.termux-agy/token`, `~/.termux-agy/start.sh`, `~/.termux/termux.properties`, `~/.bashrc`, `~/.ssh/*`, or `~/.gemini/antigravity-cli/antigravity-oauth-token*` in `Auto` mode.
   - **Fix:** Deny `Auto` auto-approval for ANY shell metacharacters / multi-command chaining / interpreter one-liners / network-pipe-to-exec / paths referencing protected system or Termux/Antigravity config/credential directories (`~/.termux-agy`, `~/.termux`, `~/.ssh`, `~/.gemini/antigravity*`, shell RC files) or writes outside the session `cwd` + explicit workspace roots. Never blanket-approve `"other"` or `"execute"` with missing command text.

2. **HIGH — Loopback Pairing Token Theft Window, Unlimited Connections, & Query-String Token Leakage (`SetupHttpServer.kt`, `BridgeClient.kt:158`)**
   - During setup/auto-upgrade, `GET /install.sh` serves the long-lived static 256-bit `pairingToken` repeatedly to any local app connecting to `127.0.0.1:49219` until polling finishes; a 4-thread fixed executor with `5000ms` timeout also permits trivial Slowloris DoS. Meanwhile `BridgeClient.kt` passes the static Bearer token in `/ws?token=...` query string rather than the `Authorization: Bearer` header.
   - **Fix:** Enforce single-use/short-lived setup nonce or one-time token provisioning / immediate setup server shutdown right after `/bridge` completion (with a one-time pairing secret header or freshly generated pairing token per install attempt + bounded concurrent socket handling & shorter header deadline), and send `Authorization: Bearer <token>` header in WebSocket upgrade requests (`BridgeClient.kt`). Keep `?token=` only as documented fallback if needed, never primary.

3. **MEDIUM-HIGH — Unchecked `cwd` on WebSocket Session RPCs & Unbounded Payload Memory (`server.rs`, `acp.rs:762-932`)**
   - Unlike `/api/fs/list`, WebSocket `session.new`, `session.load`, and `session.fork` accept arbitrary client `cwd` paths without validating against canonical `allowed_roots` (`$HOME`, `/sdcard`, `/storage/emulated/0`). `session.prompt` accepts unbounded image base64 payloads and Axum WebSocket defaults to 64 MiB frames (mobile OOM DoS).
   - **Fix:** Canonicalize and validate `cwd` on `session.new` / `session.load` / `session.fork` against `allowed_roots` (rejecting non-existent/outside paths cleanly with `bridge.error`), cap WebSocket max message size (e.g., 8 MiB), enforce per-prompt image count (<= 6), decoded size cap (<= 4 MiB each), and `image/*` MIME allowlist (`image/jpeg`, `image/png`, `image/webp`).

4. **MEDIUM — New Skill Importer Attack Surface (Zip-Slip, Symlinks, Zip-Bomb, SSRF on URL Install)**
   - **Constraint by Design:** Any new endpoint importing skills into `~/.gemini/config/skills/` MUST validate skill folder names strictly (`[a-zA-Z0-9._-]+`, rejecting `.`/`..`/slashes/nulls), extract `.zip` safely without Zip-Slip or symlinks, cap compressed/uncompressed bytes (e.g., 10 MiB max uncompressed, 256 files max) and require `SKILL.md` presence before promoting atomically to target directory, and restrict remote URL installs to `https://` URLs with SSRF / private/loopback IP rejection (except disabled/mocked in unit tests).

5. **LOW-MEDIUM — `KeepAliveService` Notification ID Collision & Plaintext Prefs Note (`KeepAliveService.kt:94`, `SettingsStore.kt`)**
   - Use deterministic non-colliding notification tags (`notify(sessionId, 4922, notif)`) instead of `sessionId.hashCode()` so concurrent background sessions never overwrite each other's alerts, and truncate notification body cleanly (`take(140)`). Use Android Keystore-backed encryption (`EncryptedFile` / AES-GCM Keystore wrapper or secure migration fallback without breaking Robolectric unit tests) for `pairingToken` in `SettingsStore` where `AndroidKeyStore` is available.

### Proven Functional Bugs to Fix
1. **BUG-1 (Critical — Missing Skills in UI):** `acp.rs:572-586` stores `available_commands_update` (156 built-in commands + `~/.gemini/config/skills`) into `sess.commands` asynchronously *after* `session/new` returns, **never broadcasting** an event to the Android client (`emit_ev` stayed `None`), so skills never appear in the composer on newly created chats!
2. **BUG-2 (Critical — Broken `/` Autocomplete):** `ComposerBar.kt:113` only checks `inputText.startsWith("/") && !inputText.contains(' ')`, fails mid-prompt / multi-skill prompts, truncates at 6 items, and overwrites the entire draft when picking an item.
3. **BUG-3 (High — History Loss, Chunk Ordering, 600s Prompt Timeout & Stuck Streaming Cursor):**
   - `acp.rs` drops `user_message_chunk` during cold `session/load`, losing user prompts in resumed sessions.
   - `session/prompt` uses a fixed 600s timeout (`acp.rs:981`), prematurely breaking long tasks while `agy` keeps running orphaned in Termux; use generous timeout or no hard 10m kill while monitoring child liveness + explicit user `session.cancel`.
   - `ChatState.kt` merges later text deltas into an `AssistantMessage` positioned *above* subsequent `ToolStepItem`s and fails to stop `isStreaming = true` on `BridgeError("prompt_failed" | "prompt_error")`.
4. **BUG-4 (High — Orchestrator Config Rejection & Wrong Default Model):** Sending `thought_level` for `Orchestrator (Neon)` / `Orchestrator (Carbon)` causes upstream rejection; filter/omit `thought_level` for models without effort variants and include Orchestrator family cleanly in `cli_parsers.rs` + Android picker.
5. **BUG-5 (Medium — Scroll Behavior & Stashed Repo Layout):** `ChatTimeline.kt` needs guaranteed jump-to-bottom on session switch (`session?.sessionId`) and stable auto-follow while streaming; codebase must live on `main` (merging `.worktrees/termux-agy-mobile` cleanly and removing dead worktree state).

---

## 3. Goals, Non-Goals, and Anti-Goals

### Goals
- Cleanly merge `feat/termux-agy-mobile` onto `main` in `/home/mukti/Projects/TermuxAgyMobile` (rebranded visually as **RustGravity Mobile** `v0.3.0`, keeping `com.mukutist.termuxagy` Android applicationId for seamless upgrade or user choice).
- **100% Real Skills Compatibility + Easy Mobile Management:**
  - Read/scan all skills (`$HOME/.gemini/config/skills`, `.gemini/antigravity-cli/builtin/skills`, workspace `.gemini/skills` & `.agents/skills`), plugins (`~/.gemini/config/config.json` + `agy plugin list --json`), and rules (`~/.gemini/AGENTS.md`, `GEMINI.md`) via bridge REST endpoints + live ACP `available_commands_update` broadcast (`session.commands`).
  - Invoke skills smoothly anywhere in composer (`/` mid-prompt, multi-skill `/modv2 /brainstorming`, ranked search + load-more), blue highlighted tokens in composer + clickable blue interactive pills in chat bubbles + `[skill](slashCommand;skill)` clipboard serialization + formatted Markdown `SKILL.md` viewer modal/sheet.
  - **Import / Install Skills directly on Android:** Upload `.zip` or `SKILL.md` via Android `OpenDocument` picker to bridge (`/api/skills/import`), import existing folder/archive from Termux `$HOME` or `/sdcard` (`/api/skills/install-path`), install from HTTPS repository/URL or zip URL (`/api/skills/install-url`), toggle/uninstall user skills (`/api/skills/remove`), and toggle/install `agy` plugins (`/api/plugins/toggle`, `/api/plugins/install`).
- **RustGravity Desktop v0.2.8 UI/UX Parity:**
  - Unified **`Worked for Xm Ys`** collapsible timeline group per response segment (combining thoughts + tool steps + duration tracking, expandable rows with Copy output), plus `update_steps` **Checklist Card** and live focus status bar.
  - Separated **Queued Messages** panel above composer (edit moves back to composer stashing current draft if needed, delete removes queued item) + **Undo** button on user prompts rolling back turn & restoring text into composer.
  - Dedicated **Error Card** above composer (`!` icon, scrollable error log, **`Copy log`** on left and **`Retry`** on right).
  - Enhanced **Navigation Drawer**: grouped by Workspace/Project, pinned/recent ordering, blue unread dot on background completion, live running ring, swipe/menu Rename/Pin/Fork/Delete session.
  - Enhanced **Settings & Quota Dialog**: Organized sections (`Skills & Plugins`, `Termux Bridge`, `Account & Quota`, `Behavior & Appearance`, `About RustGravity Mobile v0.3.0`).
- **Zero Regression & Auto-Upgrade Bridge:** Bridge `0.3.0` sets `MIN_BRIDGE_VERSION = "0.3.0"` so existing Termux installs automatically upgrade seamlessly on reconnect.

### Non-Goals
- Embedding `glibc` + 360MB `agy` inside the APK (Termux local runtime + Google OAuth remains core).
- Desktop window-splitting or Tauri WebView rewrite (pure native Jetpack Compose delivers superior mobile ergonomics, `KeepAliveService`, and ~3 MB release APK footprint).

### Anti-Goals
- Never bind setup or bridge listeners to `0.0.0.0` — strictly `127.0.0.1` loopback only.
- Never allow Zip-Slip, symlink escapes, or SSRF to loopback/private LAN inside skill import/install.
- Never allow `Auto` mode to auto-approve destructive shell tricks or writes to `~/.termux-agy`, `~/.termux`, `~/.gemini`, or shell init files.

---

## 4. Technical Architecture & Approaches Considered

### Approaches Considered
1. **Selected — Merge & Upgrade Native Kotlin Compose + Loopback Rust Bridge (`termux-agy-bridge` v0.3.0) in `/home/mukti/Projects/TermuxAgyMobile`:**
   - Reuses proven Termux UID execution (`agy acp --stdio` + Termux tools + Google OAuth), adds hardened REST/WS endpoints for Customizations, `SKILL.md` read/import/install, session delete/rename, and brings RustGravity v0.2.8 Compose components (Unified `Worked`, Checklist, Queue/Undo, Error Retry Card, Blue Skill Pills + `SKILL.md` BottomSheet).
   - *Trade-off:* Requires updating both Rust daemon (`zip` pure-Rust or safe unzip + `reqwest`/`curl` or Rust TLS? Better: check dependency weight — Termux already has `curl` + `git` OR use Rust `zip` crate with `default-features = false, features = ["deflate"]` so `.zip` extraction has ZERO shell calls and deterministic Zip-Slip safety, while `git`/`curl` or restricted HTTPS helper handles URL installs!).
2. **Rejected — Tauri v2 Android WebView inside `RustGravity`:**
   - Cannot spawn Termux `agy` due to Android SELinux UID isolation (still needs `termux-agy-bridge`), adds WebView bloat, and loses native Android `KeepAliveService` + bottom-sheet/IME fluidity already solved in `TermuxAgyMobile`.

---

## 5. Detailed Design (Files & Contracts)

### 5.1 Repository Consolidation (`TermuxAgyMobile`)
- Merge `feat/termux-agy-mobile` (`4449882` + all commits) cleanly onto `main` at `/home/mukti/Projects/TermuxAgyMobile` and retire the nested `.worktrees/termux-agy-mobile` directory so `main` is the single clean source of truth.
- Bump bridge crate version to `0.3.0`, Android `versionCode = 3`, `versionName = "0.3.0"`, `app_name = "RustGravity"`.

### 5.2 Rust Bridge (`daemon/termux-agy-bridge`) Upgrades & Security Fixes
- **Security Hardening (`auth.rs`, `fs_browse.rs`, `acp.rs`, `server.rs`, `main.rs`):**
  - Canonicalize & verify `cwd` on `session.new`, `session.load`, `session.fork` against `default_allowed_roots()`.
  - Set `DefaultBodyLimit::max(12 * 1024 * 1024)` for skill zip uploads, `WebSocketUpgrade::max_message_size(8 * 1024 * 1024)`, validate prompt images (<= 6 images, allowed `image/jpeg|png|webp|gif`, <= 5.5 MiB base64 each).
  - Harden `is_safe_auto_permission(kind, tool_name, title, command, raw_input, session_cwd)`:
    - Reject command substitution (`$(`, `` ` ``), command separators (`;`, `&&`, `||`, `\n`, `\r`, `|`), output redirections (`>`), subshell parens, interpreter eval flags (`python -c`, `node -e`, `perl -e`, `sh -c`, `bash -c`, `eval `), path-prefixed/env-prefixed dangerous binaries (`/bin/rm`, `busybox rm`, `env rm`, `chmod`, `chown`, `curl`, `wget` to pipe).
    - Reject `"edit"` / `"write"` / `"delete"` targeting sensitive config/credential directories (`~/.termux-agy`, `~/.termux`, `~/.gemini`, `~/.ssh`, `.bashrc`, `.profile`, `.zshrc`) or paths outside canonical `allowed_roots`.
    - Never auto-approve `"other"` or unknown tools or `"execute"` when command cannot be extracted safely.
  - Broaden `session/update` handler (`acp.rs`):
    - Emit `BridgeEvent::SessionCommands { session_id, commands }` whenever `available_commands_update` arrives!
    - Handle `user_message_chunk` during `session/load` replay (`StepDelta` or `UserHistory` event) so resumed sessions restore user prompts!
    - Parse `tool_call` `update_steps` / `update_focus` cleanly and track timestamps (`elapsed_ms`) on `StepDelta` / `StepTool` / `TurnDone` for `Worked for Xm Ys` duration calculation.
    - Respect model effort support on `session/set_config_option`: omit `thought_level` RPC when selected model has no effort variants (e.g., `Orchestrator (Neon)` / `Orchestrator (Carbon)`).
    - Support `session/prompt` long-running tasks safely (e.g., 1-hour idle/turn cap + child liveness checks rather than premature 600s cutoff) + `session/close` / history cleanup when deleting local session state.
    - Surface explicit `turn_failed` / error reason cleanly and include `retryable` flag.

- **New Skills, Customizations & Importer Module (`skills.rs` + HTTP Routes in `server.rs`):**
  - `GET /api/customizations`: Scans `$HOME/.gemini/config/skills`, builtin `~/.gemini/antigravity-cli/builtin/skills`, optional `?cwd=` project `.gemini/skills` & `.agents/skills`, rules (`~/.gemini/AGENTS.md`, `GEMINI.md`), and plugins (`~/.gemini/config/config.json` + `agy plugin list --json`). Returns skills `{ name, description, scope, path, estimated_tokens, excluded, removable }`, rules, plugins, and 20K budget accounting.
  - `GET /api/skills/preview?name=...`: Validates safe skill name, reads full `SKILL.md` content (up to 256 KiB) and path, returns `{ name, path, content, truncated, size_bytes }`.
  - `POST /api/skills/import` (multipart/binary zip OR JSON `{ filename, content_base64, overwrite? }`):
    - If `.md`: reads frontmatter `name:` (or sanitized filename stem), validates `[a-zA-Z0-9._-]+`, writes atomically to `$HOME/.gemini/config/skills/<name>/SKILL.md`.
    - If `.zip`: pure-Rust `zip` extraction inspecting every entry first — rejects `..`, absolute paths, backslash traversals, symlink permissions (`(mode & 0o170000) == 0o120000`), total uncompressed > 10 MiB, or > 256 files; strips single common root folder if archive wraps `<skill>/SKILL.md`; requires `SKILL.md` before activating atomically.
  - `POST /api/skills/install-path` `{ path, overwrite? }`: Validates `path` inside canonical `allowed_roots`; copies `.zip`, `SKILL.md`, or directory containing `SKILL.md` safely (skipping symlinks/escapes) into `$HOME/.gemini/config/skills/<name>/`.
  - `POST /api/skills/install-url` `{ url, overwrite? }`: Strictly requires `https://` URL (blocking `127.0.0.1`, `localhost`, private/link-local CIDRs, `file://`). Fetches raw `SKILL.md` or `.zip` archive or clones `https://github.com/...` skill repo safely with `GIT_TERMINAL_PROMPT=0` + `--depth 1` into temporary staging dir inside `$HOME/.termux-agy/tmp/`, locates `SKILL.md`, promotes safely, cleans temp dir, and triggers `refresh_customizations`.
  - `POST /api/skills/remove` `{ name }`: Only removes user-installed skills inside canonical `$HOME/.gemini/config/skills/<name>` (never builtin skills!).
  - `POST /api/plugins/toggle` `{ name, enabled }` & `POST /api/plugins/install` `{ target }`: Validates safe plugin identifier (`[a-zA-Z0-9._@-]+`, no flag injection starting with `-`), invokes `agy plugin enable|disable|install`.
  - **One-Click Auth Fallback (`POST /api/auth/login-url`, `POST /api/auth/login-complete`)**: Optional in-app `agy login` URL + code fallback mirroring RustGravity Desktop if user prefers pasting OAuth code instead of opening Termux.

### 5.3 Android Security, Client & Multi-Session State Upgrades (`app/src/...`)
- **Pairing & Network Security (`SetupHttpServer.kt`, `BridgeClient.kt`, `SettingsStore.kt`, `KeepAliveService.kt`):**
  - Generate an ephemeral one-time `setupSecret` query param (`?s=<otp>`) for `/install.sh` + `/bridge` in `SetupHttpServer`, enforce bounded concurrency & 2000ms header deadline (preventing Slowloris + unauthorized loopback exfiltration), and automatically stop `SetupHttpServer` right after `/install.sh`+`/bridge` download completes.
  - Upgrade `BridgeClient` WebSocket handshake to use `Authorization: Bearer <token>` header (`Request.Builder().header("Authorization", "Bearer $tok")`) instead of URL query parameter.
  - Add REST endpoints in `BridgeClient.kt` for `fetchCustomizations`, `previewSkill`, `importSkillFile`, `installSkillFromPath`, `installSkillFromUrl`, `removeSkill`, `togglePlugin`.
  - Fix `KeepAliveService.kt` notification identity (`mgr.notify(sessionId, NOTIFICATION_ID_ALERT, notif)` with 140-char truncation) so alerts never overwrite across sessions.
- **Skill Tokens, Blue Pills, Autocomplete & `SKILL.md` Preview (`SlashTokens.kt`, `ComposerBar.kt`, `ChatTimeline.kt`, `SkillViewerSheet.kt`):**
  - Pure Kotlin helper `SlashTokens.kt` mirroring RustGravity Desktop `src/slash_tokens.ts`:
    - `extractActiveSlashOrMention(text, cursor)` supporting `/` anywhere in the prompt (including multiple skills `/modv2 /brainstorming ...`) without clobbering surrounding text.
    - `serializeWithSlashLinks(text, skills)` & `normalizeSlashLinksForCli(text)` for `[skill](slashCommand;skill)` / `[/cmd](slashCommand;cmd)` clipboard formatting and clean CLI submission.
    - Composer blue `VisualTransformation` highlighting `/skill` & `/command` tokens live as the user types!
    - Interactive blue Skill Pills in user message bubbles (`InlineTextContent` or FlowRow/AnnotatedString click handler + tooltip/preview trigger): tapping any skill pill opens formatted **`SKILL.md` Reader Sheet** (path breadcrumb, frontmatter `name`/`description` card, rendered Markdown vs Raw toggle, Copy).
- **RustGravity v0.2.8 Chat, Queue, Undo, Error Retry & Settings UX:**
  - `ChatState.kt` chronological timeline model grouping consecutive thoughts + tools into a single collapsible **`Worked for Xm Ys`** card per response block (matching desktop `Chat.ts`), plus `ChecklistCard` (`update_steps`) and live progress bar with elapsed tick timer.
  - Queue list card directly above composer box (badge, preview, Edit button moving prompt to composer while stashing unsent draft, Trash button) + **Undo** button on user turns + **Error Retry Card** directly above composer (`!`, error log box, **`Copy log`** on left, **`Retry`** on right).
  - **Drawer & Settings Upgrade:** Grouped by workspace folder, running indicator / blue unread dot / relative age (`now`, `2m`, `1h`), Rename / Pin / Fork / Delete actions; Settings modal adding **`Skills & Plugins`** tab with search, token budget bar (`skills + mcp / 20K`), built-in + custom skill list (`SKILL.md` tap preview, Delete button for user skills), and **"Add / Import Skill"** sheet (**Pick `.zip` or `SKILL.md` from Phone**, **Browse Termux/`/sdcard`**, or **Install from HTTPS GitHub/URL**).

### 5.4 Builder Calls / Verification Scope
- Pure-Rust `zip` extraction vs `unzip` shell binary: **Use pure-Rust `zip` crate (`default-features = false, features = ["deflate"]`)** so extraction behavior, Zip-Slip prevention, and symlink rejection are deterministic and testable on Linux CI & ARM64 Android without external Termux tools.
- Visual rebranding: Rename user-visible strings (`TermuxAgy Mobile` -> `RustGravity`) across UI & manifest `strings.xml`, while keeping Android `applicationId = "com.mukutist.termuxagy"` or migrating cleanly only if user desires (default: keep `com.mukutist.termuxagy` + Termux `~/.termux-agy/` compatibility unless user asks for a separate package ID, so upgrades work cleanly on-device!).

---

## 6. Verification Plan

1. **Rust Bridge Tests (`cargo test`):** Auth, `fs_browse`, `Auto` bypass/dotfile security rejection tests (Red -> Green), `cwd` validation on `session.new`/`load`/`fork`, WebSocket payload caps, live `available_commands_update` broadcast, `user_message_chunk` replay, Orchestrator config omitting `thought_level`, skills scanner + Zip-Slip + symlink rejection + `.md`/`.zip` import + URL SSRF guard.
2. **Bridge Cross-Compile (`./scripts/build-bridge.sh`):** Verify `aarch64-unknown-linux-musl` static (or NDK) ARM64 stripped ELF updates cleanly in `app/src/main/assets/bin/arm64-v8a/termux-agy-bridge`.
3. **Android Unit Tests (`./gradlew --no-daemon testDebugUnitTest`):** `SetupHttpServerTest` (OTP challenge + Slowloris timeout + DNS rebinding 403), `BridgeClientTest` (`Authorization: Bearer` header on WS + skill endpoints), `WireModelsTest`, `SlashTokensTest`, `BridgeReducerTest` (chronological turns, unified `Worked`, Queue/Undo, Error retry state, skill updates).
4. **APK Build:** `./gradlew --no-daemon assembleDebug assembleRelease` producing verified signed Debug + R8-minified Release APKs under `dist/` with updated `SHA256SUMS` (and install/test live via `adb` if user connects Android device).
