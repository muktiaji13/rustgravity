# RustGravity v1 MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build **RustGravity**, a lightweight cross-platform (Linux & Windows) Tauri v2 desktop GUI client for Google's Antigravity CLI (`agy`) that replicates the Antigravity 2.0 dark matte interface while keeping idle CPU at ~0%, RAM around ~100–160 MB, and all heavy build/data storage on HDD.

**Architecture:** A Rust backend (`tauri` v2 + `tokio`) manages a single warm `agy --input-format stream-json --output-format stream-json` subprocess per active session, parses NDJSON events, indexes workspace files/git diffs on demand, and persists projects, settings, and conversation transcripts atomically on HDD. A framework-free Vanilla TypeScript + CSS frontend inside the OS WebView (`webkit2gtk-4.1` on Linux, Edge WebView2 on Windows) renders frame-batched (`requestAnimationFrame`), DOMPurify-sanitized chat streams matching the Antigravity 2.0 layout.

**Tech Stack:** Rust (`edition = "2021"`, `tauri = "2"`, `tauri-plugin-dialog = "2"`, `tauri-plugin-opener = "2"`, `tokio = "1"`, `serde`, `serde_json`, `ignore = "0.4"`, `uuid = "1"`), Vanilla TypeScript, Vite, Vitest, `marked`, `dompurify`.

**Spec:** `/home/mukti/Projects/MuktOS/docs/superpowers/specs/2026-12-15-rustgravity-design.md`

## Global Constraints

- Repository real path on developer machine: `/mnt/hdd/home/mukti/Projects/RustGravity` (symlinked at `/home/mukti/Projects/RustGravity`), remote `origin` set to `git@github.com:muktiaji13/rustgravity.git`.
- Build artifacts MUST NOT land on SSD `/` (`27 GB` free) or `/tmp` (`3.8 GB` `tmpfs`): all `cargo` and `npm`/Vite commands on this host run through `scripts/env-hdd.sh` setting `CARGO_TARGET_DIR=/mnt/hdd/home/mukti/.cache/rustgravity-build/target` and `TMPDIR=/mnt/hdd/home/mukti/.cache/rustgravity-build/tmp` whenever `/mnt/hdd/home/mukti` exists.
- Default application data directory resolves to `/mnt/hdd/home/mukti/.local/share/rustgravity` when `/mnt/hdd/home/mukti` exists and is writable, falling back to OS standard app data dir (`$XDG_DATA_HOME/rustgravity` / `~/.local/share/rustgravity` on Linux; `%LOCALAPPDATA%\RustGravity` on Windows).
- Zero `backdrop-filter: blur()`, zero infinite CSS animations when idle, and zero background polling `setInterval` timers while no turn is active.
- Bundled frontend JS payload must remain `< 250 KB` gzipped (no React/Vue/Monaco/heavy WASM).
- Explicit attribution in `README.md` and `Settings -> About`: UI shell by Mukti (`GPL-3.0-or-later`); AI engine, authentication, models, and Remote Control powered by Google Antigravity CLI (`agy`).

## Review Focus

1. **Raw HTML / XSS payloads inside streamed assistant Markdown or tool output** (e.g. `<script>` or `<img src=x onerror=...>`): `renderSafeMarkdown` must strip executable tags/handlers while preserving fenced code literals (tested in Task 6).
2. **ANSI spinner escape sequences (`\r⠋ ...`) and non-JSON diagnostic lines in `agy` output**: `parse_models_output` must strip ANSI/CR spinner noise (tested in Task 3), and `parse_agy_line` must ignore non-JSON noise and retain unknown JSON fields without crashing (tested in Task 4).
3. **Premature `ChildStdin` EOF or unexpected `agy` child exit mid-turn**: `SessionManager` must hold `ChildStdin` open across multiple turns on the same warm PID and emit a terminal error state (unlocking the UI) if the child exits without a `result` event (tested in Task 5).
4. **Corrupted JSON state file on disk or deleted project directory**: `Storage` must back up corrupt JSON files to `*.corrupt` and load safe defaults instead of panicking (tested in Task 2), and `SessionManager` must return a clear `Err` when a project's `cwd` no longer exists (tested in Task 5).
5. **Follow-up prompts submitted while a turn is actively streaming**: In `Queue` mode, prompts must enqueue FIFO and auto-dispatch only after `result` arrives without losing messages (tested in Task 6).

---

## File Structure

All paths below are relative to `/mnt/hdd/home/mukti/Projects/RustGravity` (accessible via `/home/mukti/Projects/RustGravity`):

- `scripts/env-hdd.sh` - Shell wrapper exporting HDD `CARGO_TARGET_DIR` and `TMPDIR` when `/mnt/hdd/home/mukti` is available.
- `scripts/install-local.sh` - Builds release binary via `env-hdd.sh` and symlinks/installs launcher into `~/.local/bin/rustgravity` + `~/.local/share/applications/rustgravity.desktop`.
- `package.json`, `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`, `index.html` - Frontend build, test config (`jsdom`), and root HTML shell.
- `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json` - Tauri v2 crate manifest and window/capability configuration (`1200x800` dark window, min `860x560`).
- `src-tauri/src/models.rs` - Domain & wire types serialized across disk and Tauri IPC.
- `src-tauri/src/storage.rs` - Default HDD/OS data path resolution, atomic JSON persistence, corrupt-file backup recovery, and CRUD for settings/projects/conversations/transcripts.
- `src-tauri/src/agy_cli.rs` - Cross-platform `agy` binary discovery, ANSI stripper, `agy models` parser & cache, `agy remote-control status|start|stop`, and `agy usage`.
- `src-tauri/src/protocol.rs` - Pure `agy` `stream-json` input formatter and output NDJSON parser + `Request Review` permission-denial detector.
- `src-tauri/src/workspace.rs` - Bounded `.gitignore`-aware project file walker (`<= 2000` files) for `@` mentions and on-demand `git status` / `git diff` runner.
- `src-tauri/src/session.rs` - Single-warm-LRU `tokio::process::Child` session controller, 5-minute idle reaper, Stop cancellation, and `retry_with_mode` continuation.
- `src-tauri/src/commands.rs` - `#[tauri::command]` IPC handlers bridging frontend invocations to `Storage`, `AgyCli`, `Workspace`, and `SessionManager`.
- `src-tauri/src/lib.rs`, `src-tauri/src/main.rs` - Tauri plugin/state registration and binary entry point.
- `src/types.ts` - TypeScript interfaces matching `models.rs` and Tauri event payloads.
- `src/ipc.ts` - Typed wrapper over `@tauri-apps/api/core` (`invoke`) and `@tauri-apps/api/event` (`listen`) with graceful browser test fallback.
- `src/markdown.ts` - `marked` + `DOMPurify` renderer producing Antigravity-styled code blocks (`language` header, `@` quote button, `Copy` button) and safe external link attributes.
- `src/stream_batcher.ts` - `requestAnimationFrame` delta coalescer updating only the in-flight step DOM target.
- `src/state.ts` - Pure state store & FIFO prompt queue reducer.
- `src/styles/tokens.css`, `src/styles/app.css` - Antigravity 2.0 dark matte theme variables and component layout rules.
- `src/ui/sidebar.ts` - Left sidebar (`+ New Conversation`, `Pinned Conversations`, `Projects` tree with filter & `📁+`, bottom `⚙️ Settings`).
- `src/ui/chat.ts` - Breadcrumb topbar, turn messages, collapsible Thinking/Tool cards, inline Permission Retry card, and copy/age footer.
- `src/ui/composer.ts` - Floating bottom pill composer (`+` attach path, `@` file popover, `/` slash menu, combined `Model + Effort` picker, `🛡️ Mode` picker, queue bar, Send/Stop button).
- `src/ui/settings_modal.ts` - Settings modal (`General`, `Models & Quota`, `Storage`, `Projects`, `About`).
- `src/ui/diff_drawer.ts` - Lazy-loaded right drawer showing `git status` changed files and unified `git diff`.
- `src/main.ts` - Frontend entrypoint connecting `ipc`, `state`, `stream_batcher`, and UI modules.
- `.github/workflows/ci.yml`, `README.md`, `LICENSE` - Ubuntu 24.04 + Windows `x86_64` build/test CI workflow, user guide with attribution, and GPL-3.0-or-later license.

---

### Task 1: HDD Repository Bootstrap, Build Guard & Tauri v2 Skeleton

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/scripts/env-hdd.sh`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/.gitignore`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/package.json`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/tsconfig.json`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/vite.config.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/vitest.config.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/index.html`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/main.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/smoke.test.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/Cargo.toml`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/build.rs`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/tauri.conf.json`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/capabilities/default.json`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/icons/icon.png`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/lib.rs`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/main.rs`

**Interfaces:**
- Consumes: `/mnt/hdd/home/mukti` mounted ext4 partition (`429 GB` free), `git@github.com:muktiaji13/rustgravity.git`.
- Produces:
  - Symlink `/home/mukti/Projects/RustGravity -> /mnt/hdd/home/mukti/Projects/RustGravity`
  - `scripts/env-hdd.sh <cmd...>` wrapper enforcing HDD `CARGO_TARGET_DIR` and `TMPDIR`
  - Compilable Tauri v2 crate (`rustgravity`) and passing Vitest harness (`npm test`).

- [ ] **Step 1: Create HDD repository directory, symlink, git remote, and copy design/plan docs**

```bash
mkdir -p /mnt/hdd/home/mukti/Projects/RustGravity/docs/superpowers/specs \
         /mnt/hdd/home/mukti/Projects/RustGravity/docs/superpowers/plans \
         /mnt/hdd/home/mukti/.cache/rustgravity-build/target \
         /mnt/hdd/home/mukti/.cache/rustgravity-build/tmp
ln -sfn /mnt/hdd/home/mukti/Projects/RustGravity /home/mukti/Projects/RustGravity
cp /home/mukti/Projects/MuktOS/docs/superpowers/specs/2026-12-15-rustgravity-design.md \
   /home/mukti/Projects/RustGravity/docs/superpowers/specs/
cp /home/mukti/Projects/MuktOS/docs/superpowers/plans/2026-12-15-rustgravity.md \
   /home/mukti/Projects/RustGravity/docs/superpowers/plans/
cd /home/mukti/Projects/RustGravity
git init -b main
git remote add origin git@github.com:muktiaji13/rustgravity.git
```

- [ ] **Step 2: Write `scripts/env-hdd.sh` and verify its target/tmp redirection test**

`scripts/env-hdd.sh` (`chmod +x`) checks `if [ -d "/mnt/hdd/home/mukti" ] && [ -w "/mnt/hdd/home/mukti" ]`, exports `CARGO_TARGET_DIR="/mnt/hdd/home/mukti/.cache/rustgravity-build/target"` and `TMPDIR="/mnt/hdd/home/mukti/.cache/rustgravity-build/tmp"`, creates both directories, and runs `exec "$@"`.

Run: `/home/mukti/Projects/RustGravity/scripts/env-hdd.sh sh -c 'echo "$CARGO_TARGET_DIR|$TMPDIR"'`
Expected: `/mnt/hdd/home/mukti/.cache/rustgravity-build/target|/mnt/hdd/home/mukti/.cache/rustgravity-build/tmp`

- [ ] **Step 3: Scaffold minimal Vite + Vitest (`jsdom`) + `marked` + `dompurify` + Tauri API frontend files and `src/smoke.test.ts`**

`package.json` dependencies: `@tauri-apps/api` (`^2.0.0`), `@tauri-apps/plugin-dialog` (`^2.0.0`), `@tauri-apps/plugin-opener` (`^2.0.0`), `dompurify` (`^3.2.0`), `marked` (`^15.0.0`). DevDependencies: `@tauri-apps/cli` (`^2.0.0`), `@types/dompurify` (`^3.0.5`), `jsdom` (`^25.0.0`), `typescript` (`^5.6.0`), `vite` (`^6.0.0`), `vitest` (`^2.1.0`).
`src/smoke.test.ts`:
```typescript
import { describe, expect, it } from "vitest";

describe("harness", () => {
  it("runs jsdom vitest suite", () => {
    document.body.innerHTML = "<div id='app'></div>";
    expect(document.getElementById("app")).not.toBeNull();
  });
});
```

- [ ] **Step 4: Scaffold `src-tauri/` (`Cargo.toml`, `tauri.conf.json`, `capabilities/default.json`, minimal `icon.png`, `lib.rs`, `main.rs`)**

`src-tauri/Cargo.toml` dependencies: `tauri = { version = "2", features = [] }`, `tauri-plugin-dialog = "2"`, `tauri-plugin-opener = "2"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `tokio = { version = "1", features = ["process", "io-util", "sync", "time", "macros", "rt-multi-thread"] }`, `ignore = "0.4"`, `uuid = { version = "1", features = ["v4"] }`, `dirs = "5"`, `tempfile = "3"` (dev-dependency).
`tauri.conf.json`: identifier `"id.my.mukutist.rustgravity"`, productName `"RustGravity"`, window `1200x800` (min `860x560`, backgroundColor `"#050608"`).

- [ ] **Step 5: Install npm packages on HDD and verify both frontend and Rust compile/test cleanly**

Run:
```bash
cd /home/mukti/Projects/RustGravity
./scripts/env-hdd.sh npm install --cache /mnt/hdd/home/mukti/.cache/rustgravity-build/npm-cache
./scripts/env-hdd.sh npm test -- --run
./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml
```
Expected: Vitest `1 passed`, Cargo `test result: ok`, and `ls -d /home/mukti/Projects/RustGravity/src-tauri/target` does NOT exist (artifacts stayed in `/mnt/hdd/home/mukti/.cache/rustgravity-build/target`).

- [ ] **Step 6: Commit**

```bash
cd /home/mukti/Projects/RustGravity
git add .
git commit -m "chore: bootstrap HDD-backed Tauri v2 workspace for RustGravity"
```

---

### Task 2: Domain Types & Atomic HDD Local Storage

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/models.rs`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/storage.rs`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: Standard library `std::fs`, `dirs::data_local_dir()`, `serde`, `uuid`.
- Produces (in `crate::models`):
  - `ExecutionMode`: `RequestReview | AcceptEdits | Plan | Turbo` (serde kebab-case)
  - `QueueMode`: `Queue | Immediate` (serde kebab-case)
  - `SendKey`: `Enter | CtrlEnter` (serde kebab-case)
  - `InterfaceLayout`: `SoftwareEngineering | KnowledgeWork` (serde kebab-case)
  - `AppSettings { agy_path: Option<String>, data_dir: String, default_model: String, default_effort: String, default_mode: ExecutionMode, sandbox_enabled: bool, remote_control_on_session: bool, interface_layout: InterfaceLayout, queue_mode: QueueMode, send_key: SendKey }`
  - `Project { id: String, name: String, path: String, created_at_ms: u64 }`
  - `UsageStats { input_tokens: u64, output_tokens: u64, thinking_tokens: u64, cache_read_tokens: u64, total_tokens: u64 }`
  - `ConversationMeta { local_id: String, agy_conversation_id: Option<String>, project_id: Option<String>, title: String, pinned: bool, created_at_ms: u64, updated_at_ms: u64, model: String, effort: String, mode: ExecutionMode, last_usage: Option<UsageStats> }`
  - `StepStatus`: `Active | Done | Error`
  - `StepKind`: `UserInput | Thinking | AgentResponse | Tool | PermissionDenied`
  - `StepRecord { step_index: usize, kind: StepKind, status: StepStatus, text: String, tool_name: Option<String>, tool_params_json: Option<String>, error_message: Option<String>, duration_seconds: Option<f64> }`
  - `TurnRecord { turn_id: String, user_text: String, created_at_ms: u64, steps: Vec<StepRecord>, usage: Option<UsageStats>, denied_actions: Vec<String> }`
  - `Transcript { local_id: String, turns: Vec<TurnRecord> }`
- Produces (in `crate::storage`):
  - `pub fn resolve_default_data_dir() -> PathBuf`
  - `pub struct Storage { root: PathBuf }` with:
    - `pub fn new(root: PathBuf) -> Result<Self, String>`
    - `pub fn load_settings(&self) -> Result<AppSettings, String>` / `pub fn save_settings(&self, s: &AppSettings) -> Result<(), String>`
    - `pub fn list_projects(&self) -> Result<Vec<Project>, String>` / `pub fn add_project(&self, path: &str) -> Result<Project, String>` / `pub fn remove_project(&self, project_id: &str) -> Result<(), String>`
    - `pub fn list_conversations(&self) -> Result<Vec<ConversationMeta>, String>` / `pub fn create_conversation(&self, project_id: Option<String>, title: &str, model: &str, effort: &str, mode: ExecutionMode) -> Result<ConversationMeta, String>` / `pub fn update_conversation(&self, meta: ConversationMeta) -> Result<ConversationMeta, String>` / `pub fn delete_conversation(&self, local_id: &str) -> Result<(), String>`
    - `pub fn load_transcript(&self, local_id: &str) -> Result<Transcript, String>` / `pub fn save_transcript(&self, t: &Transcript) -> Result<(), String>`

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/storage.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ExecutionMode;
    use tempfile::tempdir;

    #[test]
    fn test_projects_and_conversations_roundtrip_and_dedup_path() {
        let dir = tempdir().unwrap();
        let store = Storage::new(dir.path().to_path_buf()).unwrap();
        let proj_dir = dir.path().join("demo-proj");
        std::fs::create_dir_all(&proj_dir).unwrap();

        let p1 = store.add_project(proj_dir.to_str().unwrap()).unwrap();
        let p2 = store.add_project(proj_dir.to_str().unwrap()).unwrap();
        assert_eq!(p1.id, p2.id);
        assert_eq!(p1.name, "demo-proj");

        let conv = store
            .create_conversation(Some(p1.id.clone()), "First chat", "gemini-4-carbon-high", "high", ExecutionMode::RequestReview)
            .unwrap();
        assert_eq!(store.list_conversations().unwrap().len(), 1);
        store.delete_conversation(&conv.local_id).unwrap();
        assert!(store.list_conversations().unwrap().is_empty());
    }

    #[test]
    fn test_corrupt_json_recovers_with_backup() {
        let dir = tempdir().unwrap();
        let store = Storage::new(dir.path().to_path_buf()).unwrap();
        std::fs::write(dir.path().join("settings.json"), b"{not valid json").unwrap();

        let settings = store.load_settings().unwrap();
        assert_eq!(settings.default_mode, ExecutionMode::RequestReview);
        assert!(dir.path().join("settings.json.corrupt").exists());
    }
}
```

- [ ] **Step 2: Run Cargo test to verify failure**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml storage::tests`
Expected: FAIL (missing `models` and `storage` modules/definitions).

- [ ] **Step 3: Implement `models.rs` and `storage.rs`**

- `resolve_default_data_dir()` checks `Path::new("/mnt/hdd/home/mukti")`: if it is an existing writable directory, returns `/mnt/hdd/home/mukti/.local/share/rustgravity`; otherwise returns `dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("rustgravity")`.
- Default `AppSettings`: `default_model = "gemini-4-carbon-high"`, `default_effort = "high"`, `default_mode = ExecutionMode::RequestReview`, `queue_mode = QueueMode::Queue`, `send_key = SendKey::Enter`, `interface_layout = InterfaceLayout::SoftwareEngineering`.
- Atomic write helper writes serialized JSON to `<filename>.tmp.<uuid>` in the same directory, `sync_all`, and `std::fs::rename` over target. On `serde_json::from_slice` error during load, renames broken file to `<filename>.corrupt` and returns `Default::default()`.
- `delete_conversation` removes entry from `conversations_index.json` AND removes `transcripts/<local_id>.json` if present.

- [ ] **Step 4: Run Cargo tests to verify they pass**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml storage::tests`
Expected: PASS (`2 passed`).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/models.rs src-tauri/src/storage.rs src-tauri/src/lib.rs
git commit -m "feat(storage): add domain models and atomic HDD-first JSON storage"
```

---

### Task 3: `agy` CLI Discovery, Model Catalog Parser & Auxiliary Commands

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/agy_cli.rs`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/models.rs`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `crate::models::AppSettings`, `tokio::process::Command`.
- Produces (in `crate::models`):
  - `ModelEntry { id: String, display_name: String, family_label: String, effort: Option<String> }`
  - `AgyHealth { found: bool, binary_path: Option<String>, version: Option<String>, install_hint: String }`
  - `RemoteControlStatus { running: bool, raw_output: String }`
- Produces (in `crate::agy_cli`):
  - `pub fn strip_ansi_and_spinners(raw: &str) -> String`
  - `pub fn parse_models_output(raw: &str) -> Vec<ModelEntry>`
  - `pub fn fallback_models() -> Vec<ModelEntry>`
  - `pub fn locate_agy_binary(explicit_path: Option<&str>) -> Option<PathBuf>`
  - `pub async fn check_agy_health(explicit_path: Option<&str>) -> AgyHealth`
  - `pub async fn fetch_models(explicit_path: Option<&str>, cache_dir: &Path) -> Vec<ModelEntry>`
  - `pub async fn manage_remote_control(explicit_path: Option<&str>, action: &str) -> Result<RemoteControlStatus, String>` (`action` in `"status" | "start" | "stop"`)
  - `pub async fn fetch_usage(explicit_path: Option<&str>) -> Result<String, String>`
  - `pub async fn run_conversations_maintenance(explicit_path: Option<&str>, action: &str) -> Result<String, String>` (`action` in `"list" | "compact"`)

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/agy_cli.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_models_strips_ansi_spinner() {
        let sample = "\r\x1b[36m⠋\x1b[0m Fetching available models...\r⠙ Fetching available models...\rgemini-4-carbon-high           Gemini 4 Carbon (High)\ngemini-4-hydrogen-xhigh        Gemini 4 Hydrogen (XHigh)\ngemini-pro-orchestrator        Orchestrator (Carbon)\n";
        let models = parse_models_output(sample);
        assert_eq!(models.len(), 3);
        assert_eq!(models[0].id, "gemini-4-carbon-high");
        assert_eq!(models[0].family_label, "Gemini 4 Carbon");
        assert_eq!(models[0].effort.as_deref(), Some("high"));
        assert_eq!(models[1].effort.as_deref(), Some("xhigh"));
        assert_eq!(models[2].family_label, "Orchestrator (Carbon)");
        assert_eq!(models[2].effort, None);
    }

    #[test]
    fn test_locate_agy_prefers_explicit_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let fake = tmp.path().join("agy-custom");
        std::fs::write(&fake, b"#!/bin/sh\necho 1.5.22\n").unwrap();
        assert_eq!(locate_agy_binary(fake.to_str()), Some(fake));
    }
}
```

- [ ] **Step 2: Run Cargo test to verify failure**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml agy_cli::tests`
Expected: FAIL (missing `agy_cli` module).

- [ ] **Step 3: Implement `agy_cli.rs`**

- `strip_ansi_and_spinners`: removes CSI `\x1b\[[0-9;?]*[A-Za-z]` sequences and, on lines containing `\r`, keeps only the final segment after the last non-trailing `\r`.
- `parse_models_output`: splits cleaned lines, matches `<id>  +<display_name>` where `<id>` matches `^[a-z0-9][a-z0-9._-]*$` (skipping lines like `Fetching available models...`). Extracts trailing `(Low|Medium|High|XHigh|Max)` case-insensitively into `effort` (`Some("high")`, etc.) and trims it from `family_label`.
- `locate_agy_binary`: checks `explicit_path` (if file exists), then scans `std::env::var_os("PATH")` for `agy` / `agy.exe`, then checks `<HOME>/.gemini/bin/agy` (Unix) or `%USERPROFILE%\.gemini\bin\agy.exe` and `%LOCALAPPDATA%\Programs\agy\agy.exe` (Windows).
- `fetch_models`: runs `<agy> models` with a 15s timeout, writes `models_cache.json` on non-empty parse; if CLI fails or times out, loads `models_cache.json` or `fallback_models()`.

- [ ] **Step 4: Run Cargo tests to verify they pass**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml agy_cli::tests`
Expected: PASS (`2 passed`).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/agy_cli.rs src-tauri/src/models.rs src-tauri/src/lib.rs
git commit -m "feat(cli): add cross-platform agy locator, ANSI-safe model parser, and remote-control helpers"
```

---

### Task 4: `agy` `stream-json` Wire Protocol & Workspace Inspector

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/protocol.rs`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/workspace.rs`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/models.rs`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `serde_json`, `ignore::WalkBuilder`, `tokio::process::Command`.
- Produces (in `crate::protocol`):
  - `pub enum ParsedAgyEvent`:
    - `Init { conversation_id: String, model: Option<String>, permission_mode: Option<String> }`
    - `StepUpdate { conversation_id: Option<String>, step_index: usize, state: String, step_type: String, text_delta: Option<String>, thought_delta: Option<String>, tool_name: Option<String>, tool_params_json: Option<String>, error_message: Option<String>, is_permission_denial: bool, duration_seconds: Option<f64>, usage: Option<UsageStats> }`
    - `Result { conversation_id: Option<String>, status: String, response: String, error: Option<String>, duration_seconds: Option<f64>, usage: Option<UsageStats>, denied_actions: Vec<String> }`
    - `Ignored`
  - `pub fn format_user_turn_ndjson(content: &str) -> String`
  - `pub fn parse_agy_line(line: &str) -> ParsedAgyEvent`
  - `pub fn build_session_args(model: &str, effort: &str, mode: ExecutionMode, sandbox: bool, remote_control: bool, agy_conversation_id: Option<&str>) -> Vec<String>`
- Produces (in `crate::models`):
  - `GitFileChange { pub status: String, pub path: String }`
  - `GitDiffSummary { pub files: Vec<GitFileChange>, pub diff_text: String, pub is_git_repo: bool }`
- Produces (in `crate::workspace`):
  - `pub fn list_workspace_files(root: &Path, query: Option<&str>, limit: usize) -> Result<Vec<String>, String>`
  - `pub async fn inspect_git_changes(root: &Path, file_filter: Option<&str>) -> Result<GitDiffSummary, String>`

- [ ] **Step 1: Write failing unit tests in `protocol.rs` and `workspace.rs`**

In `src-tauri/src/protocol.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ExecutionMode;

    #[test]
    fn test_parse_real_spike_ndjson_and_permission_denial() {
        let init_line = r#"{"event":"init","conversation_id":"abac8134","init":{"model":"gemini-4-carbon-low","permission_mode":"request-review"}}"#;
        match parse_agy_line(init_line) {
            ParsedAgyEvent::Init { conversation_id, model, .. } => {
                assert_eq!(conversation_id, "abac8134");
                assert_eq!(model.as_deref(), Some("gemini-4-carbon-low"));
            }
            other => panic!("unexpected: {:?}", other),
        }

        let err_step = r#"{"event":"step_update","step_update":{"conversation_id":"abac8134","step_index":2,"state":"ERROR","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"ls -A"},"error":{"type":"TOOL_ERROR","message":"permission check failed for unsandboxed \"ls -A\": user denied permission"}}}}"#;
        match parse_agy_line(err_step) {
            ParsedAgyEvent::StepUpdate { is_permission_denial, tool_name, .. } => {
                assert!(is_permission_denial);
                assert_eq!(tool_name.as_deref(), Some("run_command"));
            }
            other => panic!("unexpected: {:?}", other),
        }
    }

    #[test]
    fn test_parse_agy_line_tolerates_non_json_and_unknown_fields() {
        assert!(matches!(parse_agy_line(""), ParsedAgyEvent::Ignored));
        assert!(matches!(parse_agy_line("warning: random stderr leak"), ParsedAgyEvent::Ignored));
        let future_line = r#"{"event":"step_update","future_root":123,"step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"Hi","new_nested_field":[1,2]}}"#;
        assert!(matches!(parse_agy_line(future_line), ParsedAgyEvent::StepUpdate { .. }));
    }

    #[test]
    fn test_build_session_args_maps_modes_accurately() {
        let turbo = build_session_args("gemini-4-carbon-high", "high", ExecutionMode::Turbo, false, true, Some("conv-1"));
        assert!(turbo.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(turbo.contains(&"--remote-control".to_string()));
        assert!(turbo.contains(&"conv-1".to_string()));
    }
}
```
In `src-tauri/src/workspace.rs`: test that `list_workspace_files` respects `.gitignore` (`node_modules/` excluded), returns relative slash-normalized paths, and caps output at `limit`.

- [ ] **Step 2: Run Cargo tests to verify failure**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml protocol::tests`
Expected: FAIL (missing `protocol` and `workspace` modules).

- [ ] **Step 3: Implement `protocol.rs` and `workspace.rs`**

- `format_user_turn_ndjson(content)` serializes `serde_json::json!({"event": "user", "message": {"content": content}})` + `"\n"`.
- `parse_agy_line`: trims whitespace; if not starting with `{`, returns `ParsedAgyEvent::Ignored`. Parses via `serde_json::Value` so arbitrary new fields never fail deserialization; inspects `step_update.tool_info.error.message` case-insensitively for `"permission check failed"` or `"denied permission"` to set `is_permission_denial = true`; also extracts `thought_delta` or `thinking` if present.
- `build_session_args`: always passes `--input-format stream-json --output-format stream-json --model <model> --effort <effort>`, plus `--conversation <id>` if `Some`, `--mode accept-edits` for `AcceptEdits`, `--mode plan` for `Plan`, `--dangerously-skip-permissions` for `Turbo`, `--sandbox` if `sandbox`, and `--remote-control` if `remote_control`.
- `list_workspace_files`: uses `ignore::WalkBuilder::new(root).hidden(false).git_ignore(true)` (skipping `.git/`), filters case-insensitively by `query` substring if provided, normalizes Windows `\` to `/`, stops at `limit` (capped at `2000`).
- `inspect_git_changes`: runs `git status --porcelain` and `git diff HEAD` (capped at `128 KiB` truncated cleanly with notice so huge diffs never freeze the WebView).

- [ ] **Step 4: Run Cargo tests to verify they pass**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS (all `storage`, `agy_cli`, `protocol`, and `workspace` tests pass).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/protocol.rs src-tauri/src/workspace.rs src-tauri/src/models.rs src-tauri/src/lib.rs
git commit -m "feat(protocol): add agy stream-json wire parser and bounded workspace git/file inspector"
```

---

### Task 5: Warm Multi-Turn `SessionManager` & Tauri IPC Commands

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/session.rs`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/commands.rs`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/models.rs`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `crate::storage::Storage`, `crate::agy_cli`, `crate::protocol`, `crate::workspace`.
- Produces (in `crate::models`):
  - `FrontendStreamEvent` (tagged enum emitted on Tauri channel `"agy://stream"`):
    - `TurnStarted { local_id: String, turn_id: String, pid: u32 }`
    - `SessionBound { local_id: String, agy_conversation_id: String }`
    - `StepDelta { local_id: String, turn_id: String, step: StepRecord, delta: Option<String> }`
    - `TurnFinished { local_id: String, turn_id: String, status: String, usage: Option<UsageStats>, denied_actions: Vec<String>, error: Option<String> }`
- Produces (in `crate::session`):
  - `pub type EventSink = Arc<dyn Fn(FrontendStreamEvent) + Send + Sync>;`
  - `pub struct SessionManager` with:
    - `pub fn new(storage: Arc<Storage>, sink: EventSink) -> Self`
    - `pub async fn send_turn(&self, local_id: String, prompt: String, mode_override: Option<ExecutionMode>) -> Result<String, String>` (returns `turn_id`)
    - `pub async fn stop_active(&self, local_id: &str) -> Result<(), String>`
    - `pub async fn active_pid(&self, local_id: &str) -> Option<u32>`
- Produces (in `crate::commands`, registered in `lib.rs` `tauri::generate_handler!`):
  - `get_bootstrap_state`, `save_app_settings`, `add_project_folder`, `remove_project_folder`, `create_new_conversation`, `rename_conversation`, `toggle_pin_conversation`, `delete_conversation_cmd`, `get_conversation_transcript`, `send_chat_message`, `stop_chat_generation`, `retry_turn_with_mode`, `list_project_files`, `get_project_git_diff`, `refresh_models_cmd`, `remote_control_cmd`, `get_usage_cmd`, `conversations_maintenance_cmd`.

- [ ] **Step 1: Write failing async integration tests with mock `agy` scripts in `src-tauri/src/session.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_warm_session_handles_two_turns_without_respawn() {
        let dir = tempdir().unwrap();
        let fake_agy = dir.path().join("fake-agy.sh");
        std::fs::write(
            &fake_agy,
            "#!/bin/sh\necho '{\"event\":\"init\",\"conversation_id\":\"agy-123\",\"init\":{}}'\nwhile IFS= read -r line; do\n  echo '{\"event\":\"step_update\",\"step_update\":{\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"ok\"}}'\n  echo '{\"event\":\"result\",\"result\":{\"conversation_id\":\"agy-123\",\"status\":\"SUCCESS\",\"response\":\"ok\"}}'\ndone\n",
        ).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake_agy, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut settings = store.load_settings().unwrap();
        settings.agy_path = Some(fake_agy.to_string_lossy().to_string());
        store.save_settings(&settings).unwrap();

        let proj = store.add_project(dir.path().to_str().unwrap()).unwrap();
        let conv = store.create_conversation(Some(proj.id), "Test", "gemini-4-carbon-low", "low", ExecutionMode::RequestReview).unwrap();

        let events = Arc::new(Mutex::new(Vec::new()));
        let events_clone = events.clone();
        let mgr = SessionManager::new(store.clone(), Arc::new(move |e| events_clone.lock().unwrap().push(e)));

        mgr.send_turn(conv.local_id.clone(), "Turn 1".into(), None).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let pid1 = mgr.active_pid(&conv.local_id).await.expect("process stays warm");

        mgr.send_turn(conv.local_id.clone(), "Turn 2".into(), None).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let pid2 = mgr.active_pid(&conv.local_id).await.expect("same warm process");
        assert_eq!(pid1, pid2);
        assert_eq!(store.load_transcript(&conv.local_id).unwrap().turns.len(), 2);
    }

    #[tokio::test]
    async fn test_unexpected_child_exit_emits_error_and_unlocks_turn() {
        let dir = tempdir().unwrap();
        let crash_agy = dir.path().join("crash-agy.sh");
        std::fs::write(&crash_agy, "#!/bin/sh\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&crash_agy, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(crash_agy.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();
        let conv = store.create_conversation(None, "Crash", "gemini-4-carbon-low", "low", ExecutionMode::RequestReview).unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(store, Arc::new(move |e| { let _ = tx.send(e); }));
        mgr.send_turn(conv.local_id.clone(), "Hello".into(), None).await.unwrap();

        let mut saw_error_finish = false;
        while let Ok(Some(ev)) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv()).await {
            if let FrontendStreamEvent::TurnFinished { status, .. } = ev {
                assert_eq!(status, "ERROR");
                saw_error_finish = true;
                break;
            }
        }
        assert!(saw_error_finish);
    }

    #[tokio::test]
    async fn test_missing_project_cwd_returns_clear_error() {
        let dir = tempdir().unwrap();
        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let proj_dir = dir.path().join("vanished");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let proj = store.add_project(proj_dir.to_str().unwrap()).unwrap();
        std::fs::remove_dir_all(&proj_dir).unwrap();
        let conv = store.create_conversation(Some(proj.id), "Gone", "gemini-4-carbon-low", "low", ExecutionMode::RequestReview).unwrap();

        let mgr = SessionManager::new(store, Arc::new(|_| {}));
        let err = mgr.send_turn(conv.local_id, "Hi".into(), None).await.unwrap_err();
        assert!(err.contains("Project directory does not exist"));
    }
}
```

- [ ] **Step 2: Run Cargo tests to verify failure**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml session::tests`
Expected: FAIL (missing `session` module).

- [ ] **Step 3: Implement `session.rs`, `commands.rs`, and wire Tauri `lib.rs`**

- `SessionManager` holds `Mutex<Option<WarmProcess>>` (at most 1 warm child process at any time). If the existing warm child matches `(local_id, effective_model, effective_effort, effective_mode)` and is still alive, reuse its open `ChildStdin`; otherwise cleanly close/kill the old warm child and spawn a fresh `agy` with `build_session_args` (passing `meta.agy_conversation_id.as_deref()` so multi-turn state resumes seamlessly even after mode change or idle close!).
- Background stdout reader task updates in-memory turn state, persists `Transcript` and `ConversationMeta` (`agy_conversation_id`, `updated_at_ms`, auto-title from first prompt if `"New Conversation"`, `last_usage`) on `Init` and `Result`, and emits `TurnFinished { status: "ERROR", ... }` if `ChildStdout` hits EOF while a turn is still in flight without having received `Result`.
- 5-minute idle timer (`tokio::time::sleep`) closes idle warm child automatically when no turn is active.
- `retry_turn_with_mode(local_id, elevated_mode)` calls `send_turn(local_id, "Please proceed with the previously blocked action.".into(), Some(elevated_mode))`, spawning with `--conversation <agy_id>` and the temporary `elevated_mode` while keeping `meta.mode` unchanged unless user permanently switched modes.

- [ ] **Step 4: Run Cargo tests to verify all backend tests pass**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS (all unit and async session tests pass).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/session.rs src-tauri/src/commands.rs src-tauri/src/models.rs src-tauri/src/lib.rs
git commit -m "feat(session): add warm multi-turn agy session manager and Tauri IPC commands"
```

---

### Task 6: Safe Markdown Renderer, Frame-Batched Streamer & State/Queue Store

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/types.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/markdown.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/stream_batcher.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/state.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/core.test.ts`
- Remove: `/mnt/hdd/home/mukti/Projects/RustGravity/src/smoke.test.ts`

**Interfaces:**
- Consumes: `marked`, `dompurify`.
- Produces:
  - `src/types.ts`: exact TS interfaces matching `models.rs` (`AppSettings`, `Project`, `ConversationMeta`, `Transcript`, `TurnRecord`, `StepRecord`, `ModelEntry`, `AgyHealth`, `RemoteControlStatus`, `GitDiffSummary`, `FrontendStreamEvent`).
  - `src/markdown.ts`: `export function renderSafeMarkdown(md: string): string`
  - `src/stream_batcher.ts`: `export class StreamBatcher { enqueue(key: string, fullText: string, apply: (text: string) => void): void; flushNow(): void; cancel(): void }`
  - `src/state.ts`:
    - `export interface AppState` (`settings`, `projects`, `conversations`, `activeConversationId`, `activeProjectId`, `transcripts`, `models`, `agyHealth`, `remoteStatus`, `inFlightByConv`, `queuedPromptsByConv`, `sidebarCollapsed`, `settingsOpen`, `diffDrawerOpen`, `searchQuery`)
    - `export function submitComposerPrompt(state: AppState, convId: string, text: string): { nextState: AppState; dispatchNow: string | null }`
    - `export function onTurnFinishedDequeue(state: AppState, convId: string): { nextState: AppState; dispatchNext: string | null }`

- [ ] **Step 1: Write failing Vitest unit tests in `src/core.test.ts`**

```typescript
import { describe, expect, it, vi } from "vitest";
import { renderSafeMarkdown } from "./markdown";
import { StreamBatcher } from "./stream_batcher";
import { createInitialState, onTurnFinishedDequeue, submitComposerPrompt } from "./state";

describe("renderSafeMarkdown", () => {
  it("test_sanitizes_xss_payloads_while_preserving_fenced_code", () => {
    const raw = `Hello <img src=x onerror="alert(1)"><script>evil()</script>\n\n\`\`\`rust\nfn main() { println!("<script>"); }\n\`\`\``;
    const html = renderSafeMarkdown(raw);
    expect(html).not.toContain("onerror");
    expect(html).not.toContain("<script>evil");
    expect(html).toContain("code-block-header");
    expect(html).toContain("rust");
    expect(html).toContain("&lt;script&gt;");
  });
});

describe("StreamBatcher", () => {
  it("coalesces multiple rapid deltas into a single animation frame flush", () => {
    const calls: string[] = [];
    let rafCb: FrameRequestCallback | null = null;
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => { rafCb = cb; return 1; });

    const batcher = new StreamBatcher();
    batcher.enqueue("step-1", "Hel", (t) => calls.push(t));
    batcher.enqueue("step-1", "Hello ", (t) => calls.push(t));
    batcher.enqueue("step-1", "Hello world", (t) => calls.push(t));
    expect(calls).toEqual([]);
    rafCb!(16);
    expect(calls).toEqual(["Hello world"]);
    vi.unstubAllGlobals();
  });
});

describe("Queue mode reducer", () => {
  it("test_queue_mode_enqueues_and_dequeues_fifo_on_result", () => {
    let state = createInitialState();
    state.inFlightByConv["c1"] = true;
    state.settings.queue_mode = "queue";

    const r1 = submitComposerPrompt(state, "c1", "follow up 1");
    expect(r1.dispatchNow).toBeNull();
    const r2 = submitComposerPrompt(r1.nextState, "c1", "follow up 2");
    expect(r2.nextState.queuedPromptsByConv["c1"]).toEqual(["follow up 1", "follow up 2"]);

    const d1 = onTurnFinishedDequeue(r2.nextState, "c1");
    expect(d1.dispatchNext).toBe("follow up 1");
    expect(d1.nextState.inFlightByConv["c1"]).toBe(true);
    expect(d1.nextState.queuedPromptsByConv["c1"]).toEqual(["follow up 2"]);
  });
});
```

- [ ] **Step 2: Run Vitest to verify failure**

Run: `./scripts/env-hdd.sh npm test -- --run`
Expected: FAIL (missing `markdown.ts`, `stream_batcher.ts`, `state.ts`).

- [ ] **Step 3: Implement `types.ts`, `markdown.ts`, `stream_batcher.ts`, and `state.ts`**

- `renderSafeMarkdown`: custom `marked` renderer wraps fenced code blocks in `<div class="rg-code-block"><div class="code-block-header"><span class="code-lang">${escapedLang}</span><div class="code-actions"><button type="button" class="code-quote-btn" data-action="quote-code" title="Mention in input">@</button><button type="button" class="code-copy-btn" data-action="copy-code" title="Copy code">Copy</button></div></div><pre><code>${escapedCode}</code></pre></div>` and runs output through `DOMPurify.sanitize(html, { ADD_ATTR: ["data-action", "target", "rel"] })`.
- `StreamBatcher`: stores `Map<string, { text: string; apply: (t: string) => void }>`, schedules at most one `requestAnimationFrame` while pending map is non-empty (`0` timers when idle).

- [ ] **Step 4: Run Vitest to verify tests pass**

Run: `./scripts/env-hdd.sh npm test -- --run`
Expected: PASS (`3 passed`).

- [ ] **Step 5: Commit**

```bash
git add src/types.ts src/markdown.ts src/stream_batcher.ts src/state.ts src/core.test.ts
git rm -f src/smoke.test.ts
git commit -m "feat(ui-core): add XSS-safe Markdown renderer, rAF stream batcher, and FIFO queue store"
```

---

### Task 7: Antigravity 2.0 Dark Matte UI Surfaces & Tauri Event Wiring

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/ipc.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/styles/tokens.css`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/styles/app.css`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/ui/sidebar.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/ui/chat.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/ui/composer.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/ui/settings_modal.ts`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/ui/diff_drawer.ts`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/src/main.ts`
- Modify: `/mnt/hdd/home/mukti/Projects/RustGravity/index.html`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/src/ui.test.ts`

**Interfaces:**
- Consumes: `src/types.ts`, `src/markdown.ts`, `src/stream_batcher.ts`, `src/state.ts`, Tauri IPC commands from Task 5.
- Produces:
  - `src/ipc.ts`: typed `ApiClient` (`getBootstrapState`, `saveAppSettings`, `addProjectFolder`, `removeProjectFolder`, `createNewConversation`, `renameConversation`, `togglePinConversation`, `deleteConversation`, `getConversationTranscript`, `sendChatMessage`, `stopChatGeneration`, `retryTurnWithMode`, `listProjectFiles`, `getProjectGitDiff`, `refreshModels`, `remoteControl`, `getUsage`, `conversationsMaintenance`, `onStreamEvent`).
  - `mountApp(root: HTMLElement, client: ApiClient)` in `src/main.ts` rendering the complete Antigravity 2.0 layout matching the reference screenshots:
    - Top header bar (`RustGravity` menu label, `◧` sidebar toggle, `<Project> / <Conversation>` breadcrumb, Remote Control live badge, `◨` right Files Changed drawer toggle).
    - Left sidebar (`+ New Conversation` pill, search filter input, `Pinned Conversations` section with age + folder subtitle, `Projects` tree with `📁+` add-folder dialog button & per-project conversation list + pin/rename/delete actions, `Not In Project`, bottom `⚙️ Settings`).
    - Center chat canvas (`agy` missing-binary onboarding card if `agyHealth.found === false`, user turns, assistant Markdown turns, collapsible Thinking & Tool Call cards, inline `Request Review` Permission Review card with `Approve (Accept Edits)`, `Approve Turn (Turbo)`, and `Keep Denied` buttons, message Copy + relative age row).
    - Bottom floating pill composer (`#111318`, `20px` radius: queued-messages bar above input, auto-resizing textarea, `+` file picker, `@` workspace file autocomplete popover, `/` slash-command menu for `/compact`, `/plan`, `/boost`, `/browser`, `/schedule`, `/clear`, combined `Model + Effort` dropdown, `🛡️ Mode` dropdown, `Enter` vs `Ctrl+Enter` handling, circular blue Send `→` / red-slate Stop `■` button).
    - Settings Modal matching Screenshot 2 (`General`: Interface Layout `Knowledge Work` vs `Software Engineering`, Permissions `This computer` + Remote Control daemon `Start`/`Stop`/`Refresh` & session toggle, Input Box `Queue`|`Send Immediately` and `Enter`|`Ctrl+Enter`; `Models & Quota` with `agy usage`; `Storage` showing HDD data path & `agy` binary path override; `Projects`; `About` with explicit Google `agy` attribution).
    - Lazy Right Drawer (`diff_drawer.ts`): queries `get_project_git_diff` only when opened or manually refreshed.

- [ ] **Step 1: Write failing DOM component tests in `src/ui.test.ts`**

Test via `mountApp(root, mockApiClient)` in `jsdom`:
1. Renders `+ New Conversation`, `Pinned Conversations`, `Projects`, floating composer pill with `Model + Effort` and `🛡️` mode selectors, and opens the `Settings` modal when clicking `⚙️ Settings` (verifying `General`, `Interface Layout`, `Queue`, `Ctrl+Enter`, and `Unofficial Desktop UI for Google Antigravity CLI` attribution text).
2. Clicking Send streams `StepDelta` events into the active assistant message and renders an inline Permission Review card when `TurnFinished` carries `denied_actions: ["Bash"]`, and clicking `Approve Turn (Turbo)` calls `retryTurnWithMode(convId, "turbo")`.

- [ ] **Step 2: Run Vitest to verify failure**

Run: `./scripts/env-hdd.sh npm test -- --run`
Expected: FAIL (missing `ipc.ts` and `src/ui/*` modules).

- [ ] **Step 3: Implement `tokens.css`, `app.css`, `ipc.ts`, `src/ui/*`, and `main.ts`**

- Enforce CSS tokens from Spec §5.3 (`#0b0c0f` topbar, `#0d0e12` sidebar, `#050608` chat canvas, `#0f1116` code blocks, `#111318` floating composer pill & Settings modal, `#3b82f6` circular send button; **no `backdrop-filter`** and **no infinite CSS keyframe animations**).
- Keyboard shortcuts: `Ctrl+N` new conversation, `Ctrl+B` toggle sidebar, `Ctrl+,` toggle Settings modal, `Esc` close open popover/modal.

- [ ] **Step 4: Run Vitest, Vite bundle size check, and `cargo check`**

Run:
```bash
./scripts/env-hdd.sh npm test -- --run
./scripts/env-hdd.sh npm run build
./scripts/env-hdd.sh cargo check --manifest-path src-tauri/Cargo.toml
```
Expected: All Vitest tests PASS, `dist/` builds cleanly with gzipped JS `< 250 KB`, and `cargo check` succeeds with 0 errors.

- [ ] **Step 5: Commit**

```bash
git add index.html src/
git commit -m "feat(ui): build Antigravity 2.0 dark matte interface, composer popovers, settings modal, and lazy git diff drawer"
```

---

### Task 8: Local Release Installer, Cross-Platform Linux/Windows CI & Documentation

**Files:**
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/scripts/install-local.sh`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/.github/workflows/ci.yml`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/LICENSE`
- Create: `/mnt/hdd/home/mukti/Projects/RustGravity/README.md`

**Interfaces:**
- Consumes: Complete Rust + Frontend build from Tasks 1–7.
- Produces:
  - `scripts/install-local.sh`: builds release binary via `scripts/env-hdd.sh cargo build --release --manifest-path src-tauri/Cargo.toml` (after `npm run build`), installs/symlinks binary to `~/.local/bin/rustgravity` and desktop entry `~/.local/share/applications/rustgravity.desktop`.
  - `.github/workflows/ci.yml`: runs `npm test`, `npm run build`, `cargo test`, and Tauri bundle builds across `ubuntu-24.04` (`.deb` / AppImage compatible with Ubuntu 24.04 / Debian) and `windows-latest` (`x86_64-pc-windows-msvc` `.exe` / NSIS installer).
  - `README.md` & `LICENSE` (`GPL-3.0-or-later`): clear Linux + Windows setup instructions, HDD storage architecture notes, and prominent disclaimer that RustGravity is an unofficial UI wrapper by Mukti around Google's `agy` CLI.

- [ ] **Step 1: Create `LICENSE`, `README.md`, `scripts/install-local.sh`, and `.github/workflows/ci.yml`**

Ensure `scripts/install-local.sh` (`chmod +x`) verifies `dist/` is built first, compiles `--release` into `/mnt/hdd/home/mukti/.cache/rustgravity-build/target/release/rustgravity`, copies the stripped binary (~10–15 MB) to `~/.local/bin/rustgravity`, and writes `~/.local/share/applications/rustgravity.desktop`.

- [ ] **Step 2: Run full end-to-end verification (unit tests, release build, SSD disk check)**

Run:
```bash
cd /home/mukti/Projects/RustGravity
./scripts/env-hdd.sh npm test -- --run
./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml
./scripts/install-local.sh
ls -lh ~/.local/bin/rustgravity
df -h / /mnt/hdd
```
Expected:
- All Vitest & Cargo tests PASS.
- `~/.local/bin/rustgravity` binary exists and is executable (`--version` or binary header verified).
- SSD `/` free space (`~27G`) is not consumed by Cargo `target/` (which resides under `/mnt/hdd/home/mukti/.cache/rustgravity-build/`).

- [ ] **Step 3: Commit final packaging & CI files**

```bash
git add LICENSE README.md scripts/install-local.sh .github/workflows/ci.yml
git commit -m "chore(release): add local Linux installer, Ubuntu/Windows CI workflow, and documentation"
```
