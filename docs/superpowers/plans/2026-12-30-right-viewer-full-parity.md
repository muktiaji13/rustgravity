# RustGravity v0.3.0 Implementation Plan

> **For agentic workers:** Executing natively via `test-driven-development` + Guard-mode `code-humanizer`.

**Goal:** Implement Universal Right Sidebar Viewer (Code, `.md` Preview/Raw, Images, Video `Range` streaming, native `Window::add_child` Web tab), Full Antigravity Feature Parity (Interactive Colored Git Diff/Stage/Discard, MCP Manager, Skill Import/Create/Remove, Plugin Install/Validate/Uninstall, Rules/Workflows Viewer, `Ctrl+P`, `Ctrl+F`, Export `.md`, Fork, `--add-dir`, `--agent`, Image Paste/Drop), Settings Antigravity Update Checker, AI-Generated Conversation Titles, SEO updates, and verified Performance/RAM benchmarks.

**Tech Stack:** Rust + Tauri v2 (`2.13.1`, `unstable` multiwebview + custom `rgmedia` URI scheme), Vanilla TypeScript (`marked`, `dompurify`, `uqr`), Vitest + JSDOM, Cargo test.

**Spec:** `docs/superpowers/specs/2026-12-30-right-viewer-full-parity-design.md`

## Global Constraints
- Preserve zero-framework Vanilla TypeScript UI and keep idle RSS under ~160 MB (child WebView must be created strictly on-demand and destroyed on tab/panel close; hidden while modals/menus are open).
- Keep all Cargo/npm builds routed through `./scripts/env-hdd.sh` cleanly.
- No binary bytes or unbounded files over Tauri JSON IPC; local media files use tokenized `rgmedia` protocol with HTTP `Range` chunking and canonical path validation.
- Maintain backward compatibility for all 39 existing Vitest tests and all existing Cargo tests.

## Review Focus
1. Path traversal / Zip-Slip / special device reads (`/dev/*`, `/proc/*`, `../`, symlink escapes) in `open_local_path_viewer`, `rgmedia` handler, `import_user_skill`, and `git_file_action`.
2. Windows `Window::add_child` deadlock & native overlay clipping (`Settings`, `Overview`, `Quick-Open`, popovers covering child WebView).
3. Video HTTP `Range` `206` boundary math & graceful Linux codec fallback when H.264 decoder is absent.
4. AI title race condition when user manually renames a conversation while Turn 1 or background title synthesis is in flight (`title_source == "user"` must win).
5. `link_open_mode` behavior across Tauri runtime (`side-panel`) vs test mocks (`openExternalUrl` fallback) and `Ctrl/Cmd+Click`.

---

### Task 1: Media & Local File Viewer Backend (`media_viewer.rs`, `Cargo.toml`, `tauri.conf.json`, `lib.rs`)
- TDD red tests for `open_local_path_viewer` (file:// + `#L10-L20`, Windows drive URI, directory rejection, `/dev/null`/non-regular rejection, markdown vs code vs image vs video vs pdf classification), `MediaRegistry` token lookup + LRU eviction + HTTP `Range` parsing/206 slicing, and `save_composer_image_attachment`.
- Add `zip = { version = "2", default-features = false, features = ["deflate"] }` (pure Rust, small, offline safe zip handling) + `tauri` `unstable` feature in `Cargo.toml`.
- Update `tauri.conf.json` CSP (`rgmedia:` + `http://rgmedia.localhost` in `img-src`/`media-src`) and register `rgmedia` async URI scheme protocol in `lib.rs`.

### Task 2: Native On-Demand Child WebView (`web_preview.rs`)
- Implement `open_or_navigate_web_preview`, `update_web_preview_bounds`, `set_web_preview_visible`, `web_preview_control` (`reload`/`back`/`forward`/`close`) with strict `http://` & `https://` URL validator unit tests and `spawn_blocking` off main-thread creation.

### Task 3: Git Actions, Customizations Explorer, Skill Importer, MCP/Plugin CLI & Antigravity Update Checker
- `workspace.rs`: Add colored hunk-friendly diff metadata / `git_file_action` (`stage`, `unstage`, `discard`, `stage-all`, `unstage-all`, `commit`) + `export_transcript_markdown_file` + TDD tests (rejecting `../` and `-flag` path args).
- `antigravity_sync.rs`: Extend `inspect_conversation_overview` to include image/video files in `brain/`, `.tempmediaStorage/`, `scratch/`; extend `scan_customizations` to include workspace `.agents/` rules/skills, `workflows`, `mcp_servers`, and `agents`; implement `import_user_skill` (folder, `SKILL.md`, Zip-Slip-safe `.zip`), `create_user_skill`, `remove_user_skill` (protecting Built-in).
- `agy_cli.rs`: Wrap `install_agy_plugin`, `uninstall_agy_plugin`, `validate_agy_plugin`, `add_agy_mcp`, `remove_agy_mcp`, `toggle_agy_mcp`, `list_agy_agents`, `check_antigravity_updates`, `update_agy_cli`, `restart_agy_server`, plus GitHub latest release check using existing OS `curl` pattern.

### Task 4: AI-Generated Conversation Titles + `--add-dir` / `--agent` Session Support
- Update `models.rs` (`title_source`, `additional_dirs`, `agent`), `protocol.rs` (`build_session_args` supporting `--add-dir` and `--agent`), `storage.rs` (`merge_imported_state` adopting AI titles when `title_source != "user"`), and `session.rs` (keeping provisional state on Turn 1 + non-blocking AI title sync/synthesis on Turn 1 completion without blocking chat turns or overwriting user renames). Add Rust unit + async tests.

### Task 5: Frontend Universal Right Sidebar, Interactive Diff, Customizations/Updates UI, Quick-Open (`Ctrl+P`), In-Chat Search (`Ctrl+F`), Fork/Export, Image Paste/Drop
- Update `src/types.ts`, `src/ipc.ts`, `src/state.ts`.
- Create modular UI helpers `src/ui/right_viewer.ts` and `src/ui/quick_open.ts`, upgrade `src/ui/right_panel.ts`, `src/ui/chat.ts`, `src/ui/composer.ts`, `src/ui/overview_panel.ts`, `src/ui/settings_modal.ts`, `src/main.ts`, `src/styles/app.css`.
- Wire drag-resizable drawer width, Viewer Back/Forward history, all click triggers (`file://`, `@file`, chat step paths, brain media, Skills/Rules/Workflows, `https://` -> Web tab), modal auto-hide for child WebView, and full Settings controls.
- Write comprehensive JSDOM tests in `src/ui.test.ts` and `src/core.test.ts`.

### Task 6: SEO Refresh, Live App Testing, RAM Benchmarking & Documentation
- Update `docs/robots.txt`, `docs/sitemap.xml`, `docs/index.html`, `README.md`, `package.json`, `tauri.conf.json`, `Cargo.toml` (`0.3.0`), GitHub repo description/homepage/topics (`gh repo edit` if responsive).
- Run `npm test -- --run`, `npm run build`, `./scripts/env-hdd.sh cargo test`, build release binary, launch & profile real RSS/PSS memory across states (idle, viewer, media, webview) vs Antigravity Electron, build the new RAM table, and run a senior whole-branch review!
