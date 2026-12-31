# TermuxAgy Mobile Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build **TermuxAgy Mobile**, a native Kotlin + Jetpack Compose Android client (`com.mukutist.termuxagy`) inspired by RustGravity, connected over `127.0.0.1` to a Rust ACP daemon (`termux-agy-bridge`) running inside Termux (`agy acp --stdio`) with concurrent multi-session support.

**Architecture:** A lightweight `aarch64-linux-android` Rust HTTP/WebSocket daemon inside Termux supervises one multiplexed `agy acp --stdio` child process, maintains bounded per-session turn replay buffers so chats survive app backgrounding/tab switches, enforces 256-bit Bearer authentication, and bridges REST/WS APIs to the Android Compose UI. The Android app pairs with Termux over an ephemeral loopback setup server (`127.0.0.1:49219`) and wakes Termux via `com.termux.RUN_COMMAND` Intents.

**Tech Stack:** Rust (`tokio`, `axum`, `serde_json`, `subtle`, `uuid`, `futures-util`) cross-compiled to `aarch64-linux-android`; Android Gradle `8.11.1`, AGP `8.7.3`, Kotlin `2.0.21`, Jetpack Compose BOM `2024.12.01`, Material 3, OkHttp `4.12.0`, Kotlinx Serialization `1.7.3`, JUnit 4 + MockWebServer + Robolectric.

**Spec:** `/home/mukti/Projects/TermuxAgyMobile/docs/superpowers/specs/2026-12-25-termux-agy-mobile-design.md`

## Global Constraints

- App package & namespace: `com.mukutist.termuxagy`; repo root: `/home/mukti/Projects/TermuxAgyMobile`.
- Android SDK levels: `minSdk = 26`, `compileSdk = 35`, `targetSdk = 35`, JVM 17 (`arm64-v8a` primary ABI).
- Rust bridge strictly binds `127.0.0.1` (default port `49220`); setup HTTP server strictly binds `127.0.0.1` (default port `49219`). Never bind `0.0.0.0`.
- Every bridge route except `GET /health` (`{"ok":true,"bridge_version":"0.1.0"}`) MUST validate a 32-byte hex Bearer token via constant-time comparison (`Authorization: Bearer <token>` or `/ws?token=<token>`).
- Never log Bearer tokens or `~/.gemini` OAuth tokens to stdout, stderr, or `logcat`.
- Single multiplexed `agy acp --stdio` child process (never pass `--process-per-session`).
- Never call ACP `session/load` for a `session_id` already tracked in `LiveSession`; always replay the in-memory turn buffer via `session.attach`.
- Preserve RustGravity dark palette tokens verbatim: `#050608`, `#0B0C0F`, `#0D0E12`, `#111318`, `#1A1D24`, `#0F1116`, `#1A1C23`, `#1E222A`, `#262932`, `#3B82F6`, `#22C55E`, `#F59E0B`, `#EF4444`, `#E8EAED`, `#C4C7CC`, `#7C828D`, `#8AB4F8`.
- `fs/list` MUST canonicalize paths and restrict browsing strictly inside canonical Termux `$HOME` or `/sdcard` / `/storage/emulated/0`.

## Review Focus

1. **Calling ACP `session/load` on an active background session cancels its running turn** -> `session.attach` and `session.load` must check `LiveSession` map first and replay buffered events without invoking ACP `session/load`; pinned in Task 3 (`test_attach_replays_live_session_without_acp_load`).
2. **Orphaned `permission.request` on client disconnect & per-session `Turbo` leak** -> WebSocket drop while `Request Review` awaits user confirmation must keep `pending_permissions` alive in memory without auto-approving, and enabling `Turbo` on Session B must never auto-approve `Request Review` prompts in Session A; pinned in Task 3 (`test_disconnect_preserves_request_review_permission_and_turbo_isolates_per_session`).
3. **Path traversal or symlinks escaping Termux `$HOME` / `/sdcard` via `/api/fs/list`** -> Reject `..` escapes, symlinks pointing outside allowed roots, and system paths (`/etc`, `/data/data/com.android`) with `403`; pinned in Task 2 (`test_fs_list_rejects_path_traversal_and_disallowed_roots`).
4. **Malformed lines / stderr bursts / unexpected exit from `agy acp --stdio`** -> ACP reader must skip non-JSON lines safely and broadcast `bridge.error` + fail in-flight pending turns when child exits unexpectedly; pinned in Task 3 (`test_acp_reader_ignores_garbage_lines_and_emits_error_on_exit`).
5. **Cross-session event leakage in mobile UI while multitasking** -> Incoming `step.delta`, `step.tool`, `permission.request`, `usage.update`, and `turn.done` must isolate strictly by `session_id` inside `TermuxAgyViewModel` state and raise the non-blocking background alert banner when an inactive session requests permission; pinned in Task 6 (`BridgeReducerTest.backgroundSessionEventsDoNotPolluteActiveChat`).

---

### Task 1: Host Build Toolchain & Git Repo Initialization

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/.gitignore`
- Create: `/home/mukti/Projects/TermuxAgyMobile/local.properties`
- Create: `/home/mukti/Projects/TermuxAgyMobile/.cargo/config.toml` (only if explicit linker env is supplemented by config; otherwise wired in build script)
- Create: `/home/mukti/Projects/TermuxAgyMobile/scripts/build-bridge.sh`

**Interfaces:**
- Produces: Host JDK 17 (`JAVA_HOME`), Android SDK at `/home/mukti/.android-sdk` (`platform-tools`, `platforms;android-35`, `build-tools;35.0.0`, `ndk;26.1.10909125`), Rust target `aarch64-linux-android`, initialized git repo at `/home/mukti/Projects/TermuxAgyMobile`.

- [ ] **Step 1: Install OpenJDK 17 & Android SDK Command-Line Tools**
  Install `openjdk-17-jdk` and `unzip`/`curl` if missing, download official Android `commandlinetools-linux` to `/home/mukti/.android-sdk/cmdline-tools/latest`, accept licenses, and install `"platform-tools"`, `"platforms;android-35"`, `"build-tools;35.0.0"`, `"ndk;26.1.10909125"`.
  Verify: `java -version && /home/mukti/.android-sdk/build-tools/35.0.0/apksigner --version && ls /home/mukti/.android-sdk/ndk/26.1.10909125/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android24-clang`
  Expected: OpenJDK 17 printed, `apksigner` runs cleanly, NDK clang binary exists.

- [ ] **Step 2: Install Rust `aarch64-linux-android` target**
  Run: `rustup target add aarch64-linux-android`
  Expected: `aarch64-linux-android` listed in `rustup target list --installed`.

- [ ] **Step 3: Initialize git repository and toolchain files**
  Initialize `/home/mukti/Projects/TermuxAgyMobile` (`git init`), write `.gitignore` (excluding `target/`, `.gradle/`, `build/`, `*.apk` except `dist/`, `local.properties`), write `local.properties` (`sdk.dir=/home/mukti/.android-sdk`), and write `scripts/build-bridge.sh` that compiles `daemon/termux-agy-bridge` for `aarch64-linux-android` using `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=.../aarch64-linux-android24-clang` and copies the stripped binary to `app/src/main/assets/bin/arm64-v8a/termux-agy-bridge`.

- [ ] **Step 4: Commit repo baseline**
  ```bash
  git add docs/superpowers/ .gitignore scripts/build-bridge.sh
  git commit -m "chore: initialize TermuxAgyMobile repository and spec/plan"
  ```

---

### Task 2: Rust Bridge Core — Auth, FS Guard, State & CLI/Usage Parsers

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/Cargo.toml`
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/src/auth.rs`
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/src/fs_browse.rs`
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/src/cli_parsers.rs`
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/src/state.rs`

**Interfaces:**
- Produces:
  - `auth::verify_bearer_token(expected: &[u8], provided: &str) -> bool`
  - `fs_browse::list_directory(requested: Option<&str>, allowed_roots: &[PathBuf]) -> Result<FsListResponse, BridgeHttpError>`
  - `cli_parsers::parse_models_output(raw: &str) -> Vec<ModelOption>`
  - `cli_parsers::parse_usage_output(raw: &str, fetched_at_ms: u64) -> QuotaSnapshot`
  - `cli_parsers::compute_local_token_analytics(gemini_dirs: &[PathBuf]) -> TokenAnalyticsSnapshot`
  - `state::{ExecutionMode, SessionStatus, LiveSession, BridgeEvent, PendingPermission, MAX_TURN_BUFFER_EVENTS}`

- [ ] **Step 1: Write failing unit tests in `auth.rs`, `fs_browse.rs`, `cli_parsers.rs`, and `state.rs`**
  Include:
  - `test_verify_bearer_token_constant_time`: valid token returns `true`, wrong length / single-bit mismatch / empty returns `false`.
  - `test_fs_list_rejects_path_traversal_and_disallowed_roots`: temporary dir as `$HOME` + sibling disallowed `/outside` dir + symlink pointing `/outside`; assert `"../outside"` and symlink fail with `Forbidden` while valid subdir inside `$HOME` succeeds with sorted directories-first listing.
  - `test_parse_usage_json_and_token_analytics`: feeds captured `agy usage --json` structure (`Gemini Models`, `Claude and GPT models`, `remaining_fraction`, `reset_time`) plus sample `transcript.jsonl` lines and verifies exact percentages, window mapping, and 24h vs all-time sums.
  - `test_session_turn_buffer_evicts_oldest_beyond_2000`: pushes 2,050 events into `LiveSession::push_turn_event` and asserts `len() == 2000` and earliest kept seq is `50`.

- [ ] **Step 2: Run tests to verify failure**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge && cargo test`
  Expected: FAIL (modules unimplemented).

- [ ] **Step 3: Implement `Cargo.toml`, `auth.rs`, `fs_browse.rs`, `cli_parsers.rs`, and `state.rs`**
  - Use `subtle::ConstantTimeEq` in `auth.rs`.
  - Use `std::fs::canonicalize` + prefix check against canonicalized `allowed_roots` (`$HOME`, `/sdcard`, `/storage/emulated/0` when existing) in `fs_browse.rs`.
  - Parse both ACP `configOptions` family/effort and `agy models` / `agy usage --json` + text fallback cleanly in `cli_parsers.rs`.
  - Define bounded `VecDeque<BridgeEvent>` (`MAX_TURN_BUFFER_EVENTS = 2000`) and per-session `ExecutionMode` (`RequestReview`, `AcceptEdits`, `Auto`, `Plan`, `Turbo`) in `state.rs`.

- [ ] **Step 4: Run tests to verify pass**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge && cargo test`
  Expected: PASS (all unit tests green).

- [ ] **Step 5: Commit**
  ```bash
  git add daemon/termux-agy-bridge
  git commit -m "feat(bridge): implement auth, safe fs browser, parsers, and session state"
  ```

---

### Task 3: Rust Bridge ACP Multiplexer, HTTP/WS Server & Cross-Compile

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/src/acp.rs`
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/src/server.rs`
- Create: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/src/main.rs`
- Test: `/home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge/tests/acp_multiplex_test.rs`

**Interfaces:**
- Consumes: `auth`, `fs_browse`, `cli_parsers`, `state`.
- Produces:
  - `acp::AcpSupervisor::spawn(agy_bin: PathBuf, broadcast: broadcast::Sender<ServerBroadcast>)`
  - Methods: `new_session`, `attach_or_load_session`, `fork_session`, `send_prompt`, `cancel_turn`, `set_config`, `reply_permission`, `list_sessions`, `status_snapshot`, `models_snapshot`
  - Binary artifact: `app/src/main/assets/bin/arm64-v8a/termux-agy-bridge`
  - Exact WS wire protocol matching Section 4.2 of the design spec.

- [ ] **Step 1: Write failing integration tests in `tests/acp_multiplex_test.rs`**
  Spawn a mock Python/shell ACP script mimicking `agy acp --stdio` JSON-RPC framing (`initialize`, `authenticate`, `session/new`, `session/list`, `session/load`, `session/update`, `session/request_permission`) and test:
  - `test_attach_replays_live_session_without_acp_load`: start prompt in `session A`, keep turn running, invoke `session.attach` and `session.load` for `session A` -> verify replay buffer returns buffered events and mock ACP **never** receives `session/load` for `session A`.
  - `test_disconnect_preserves_request_review_permission_and_turbo_isolates_per_session`: mock ACP emits `session/request_permission` on `session A` (`RequestReview`) and `session B` (`Turbo`); assert `session B` auto-replies allow immediately while `session A` holds pending permission even after WebSocket client drops & reconnects.
  - `test_acp_reader_ignores_garbage_lines_and_emits_error_on_exit`: mock ACP prints invalid stderr/stdout non-JSON noise then terminates mid-turn -> verify earlier valid frames survive and `bridge.error` + idle recovery fire cleanly.
  - `test_http_auth_rejects_missing_token_and_health_is_minimal`: `/health` returns `200` with `{"ok":true,...}` only; `/api/status` without valid Bearer returns `401`.

- [ ] **Step 2: Run integration tests to verify failure**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge && cargo test --test acp_multiplex_test`
  Expected: FAIL (`acp` and `server` modules missing).

- [ ] **Step 3: Implement `acp.rs`, `server.rs`, and `main.rs`**
  - `acp.rs`: Single multiplexed child process (`agy acp --stdio` or custom `--agy-bin` arg for testing), background stdin writer + stdout JSON-RPC dispatcher, `initialize` -> `authenticate` (`oauth-personal`; emits `auth_required` error event if unauthenticated), pending oneshot map by `id`, `LiveSession` turn buffering, per-session `ExecutionMode` mapping (`RequestReview`->`default`, `AcceptEdits`->`accept-edits`, `Auto`->`auto`, `Plan`->`plan`, `Turbo`->`auto` + auto-reply `allow_once`/`allow` in bridge), auto-restart on unexpected crash when next command arrives.
  - `server.rs`: `axum` router bound exclusively to `127.0.0.1:<port>`, Bearer auth extractor (`Authorization: Bearer` or `?token=` on `/ws`), `/health`, `/api/status`, `/api/models`, `/api/usage`, `/api/fs/list`, `/api/sessions`, `/ws`.
  - `main.rs`: CLI flags (`--bind 127.0.0.1:49220`, `--token-file`, `--agy-bin`), PID lockfile management, clean SIGTERM/SIGINT child shutdown.

- [ ] **Step 4: Run all Rust tests**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile/daemon/termux-agy-bridge && cargo test`
  Expected: PASS (all unit and integration tests green).

- [ ] **Step 5: Cross-compile ARM64 bridge binary for Android APK**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile && ./scripts/build-bridge.sh && file app/src/main/assets/bin/arm64-v8a/termux-agy-bridge`
  Expected: `ELF 64-bit LSB shared object / pie executable, ARM aarch64`, zero errors.

- [ ] **Step 6: Commit**
  ```bash
  git add daemon/termux-agy-bridge app/src/main/assets/bin/arm64-v8a/termux-agy-bridge
  git commit -m "feat(bridge): implement multiplexed ACP daemon and compile ARM64 bridge binary"
  ```

---

### Task 4: Android Gradle Project Scaffold, Dark Theme, Wire Models & Preferences

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/settings.gradle.kts`
- Create: `/home/mukti/Projects/TermuxAgyMobile/build.gradle.kts`
- Create: `/home/mukti/Projects/TermuxAgyMobile/gradle.properties`
- Copy: Gradle wrapper files from `/home/mukti/Projects/MFlow/gradle/` & `gradlew`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/build.gradle.kts`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/proguard-rules.pro`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/AndroidManifest.xml`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/res/values/strings.xml` & `themes.xml`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/theme/Theme.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/model/WireModels.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/data/SettingsStore.kt`
- Test: `/home/mukti/Projects/TermuxAgyMobile/app/src/test/java/com/mukutist/termuxagy/model/WireModelsTest.kt`

**Interfaces:**
- Produces:
  - Package `com.mukutist.termuxagy`, `RgPalette` colors matching spec verbatim.
  - `@Serializable` DTOs: `BridgeStatusDto`, `ActiveSessionSummary`, `ModelsCatalogDto`, `UsageSnapshotDto`, `FsListDto`, `SessionsListDto`, `WsClientMessage`, `WsServerEvent`, `ExecutionMode` (`REQUEST_REVIEW`, `ACCEPT_EDITS`, `AUTO`, `PLAN`, `TURBO`).
  - `SettingsStore(context: Context)`: persistent `pairingToken`, `lastWorkspacePath`, `keepAliveEnabled`, `defaultModelId`, `defaultEffort`, `defaultMode`.

- [ ] **Step 1: Write failing unit test `WireModelsTest.kt`**
  Test serialization/deserialization of every `WsServerEvent` (`session.ready`, `session.replay`, `step.delta`, `step.tool`, `permission.request`, `usage.update`, `turn.done`, `bridge.error`) including polymorphic or sealed JSON decoding with `session_id` and unknown field tolerance (`ignoreUnknownKeys = true`).

- [ ] **Step 2: Scaffold Gradle wrapper & Android module configuration**
  Create `settings.gradle.kts`, root `build.gradle.kts`, `app/build.gradle.kts` (`minSdk 26`, `targetSdk 35`, `compileSdk 35`, `ndk { abiFilters += listOf("arm64-v8a") }`), `AndroidManifest.xml` (declaring `INTERNET`, `POST_NOTIFICATIONS`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`, `com.termux.permission.RUN_COMMAND`, `<queries><package android:name="com.termux" /></queries>`, `usesCleartextTraffic="true"` restricted safely or via `network_security_config.xml` allowing `127.0.0.1` loopback cleartext only!), `Theme.kt`, `WireModels.kt`, `SettingsStore.kt`.
  Note security polish: use `android:networkSecurityConfig="@xml/network_security_config"` allowing cleartext ONLY for `127.0.0.1` / `localhost`!

- [ ] **Step 3: Run unit tests**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile && ./gradlew --no-daemon testDebugUnitTest`
  Expected: `BUILD SUCCESSFUL`, `WireModelsTest` passes.

- [ ] **Step 4: Commit**
  ```bash
  git add settings.gradle.kts build.gradle.kts gradle.properties gradlew gradle/ app/
  git commit -m "chore(android): scaffold TermuxAgyMobile Gradle project, theme, and wire models"
  ```

---

### Task 5: Loopback Setup Server, Termux Launcher, BridgeClient & Keep-Alive Service

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/network/SetupHttpServer.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/network/TermuxIntentLauncher.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/network/BridgeClient.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/service/KeepAliveService.kt`
- Test: `/home/mukti/Projects/TermuxAgyMobile/app/src/test/java/com/mukutist/termuxagy/network/BridgeClientTest.kt`
- Test: `/home/mukti/Projects/TermuxAgyMobile/app/src/test/java/com/mukutist/termuxagy/network/SetupHttpServerTest.kt`

**Interfaces:**
- Consumes: `model/WireModels.kt`, `data/SettingsStore.kt`.
- Produces:
  - `SetupHttpServer(assetLoader: () -> InputStream, token: String, port: Int = 49219)`: `start()`, `stop()`, `buildInstallScript(token: String, bridgePort: Int = 49220): String`.
  - `TermuxIntentLauncher`: `hasRunCommandPermission(context)`, `wakeBridge(context): Boolean`, `openTermuxApp(context): Boolean`, `manualStartCommand(): String`.
  - `BridgeClient(baseUrl: String, tokenProvider: () -> String)`: `checkHealth(): Boolean`, `fetchStatus()`, `fetchModels()`, `fetchUsage()`, `listDirectory(path)`, `listSessions(cwd)`, `connectWebSocket()`, `send(msg: WsClientMessage)`, `events: SharedFlow<WsConnectionEvent>`.
  - `KeepAliveService`: Android Foreground Service (`FOREGROUND_SERVICE_TYPE_DATA_SYNC`) showing active session count + posting high-priority alert notifications on background `turn.done` / `permission.request`.

- [ ] **Step 1: Write failing tests `BridgeClientTest.kt` and `SetupHttpServerTest.kt`**
  - `BridgeClientTest`: Uses OkHttp `MockWebServer` to verify `Authorization: Bearer <token>` header is attached on REST requests, `/ws?token=<token>` connects and decodes streamed `step.delta` + `permission.request`, and `401` surfaces typed `Unauthorized` error.
  - `SetupHttpServerTest`: Spins up `SetupHttpServer` on ephemeral loopback port `:0` with dummy binary bytes, fetches `GET /install.sh` and `GET /bridge` over HTTP, asserts generated `install.sh` writes `~/.termux-agy/token`, configures `allow-external-apps = true`, avoids echoing token to log, and `/bridge` returns exact asset bytes.

- [ ] **Step 2: Run unit tests to verify failure**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile && ./gradlew --no-daemon testDebugUnitTest`
  Expected: FAIL (`BridgeClient` and `SetupHttpServer` unimplemented).

- [ ] **Step 3: Implement `SetupHttpServer.kt`, `TermuxIntentLauncher.kt`, `BridgeClient.kt`, and `KeepAliveService.kt`**
  - Ensure `SetupHttpServer` sets `reuseAddress = true`, binds strictly `InetAddress.getByName("127.0.0.1")` (trying preferred `49219` with ephemeral `:0` fallback and exposing `actualPort`), rejects oversized requests, and handles `/install.sh` and `/bridge` cleanly even for concurrent curl probes.
  - Ensure `TermuxIntentLauncher` uses exact Termux v0.118 `RunCommandService` extras (`com.termux.RUN_COMMAND_PATH = "/data/data/com.termux/files/home/.termux-agy/start.sh"`, `com.termux.RUN_COMMAND_BACKGROUND = true`) and catches `SecurityException` / `IllegalStateException` if HiOS restricts background service starts.
  - Ensure `BridgeClient` automatically schedules exponential backoff reconnect (`1s..8s`) when Android drops WebSocket cleanly or ungracefully, and emits `Connected` event so ViewModel automatically re-attaches active/open sessions.

- [ ] **Step 4: Run unit tests to verify pass**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile && ./gradlew --no-daemon testDebugUnitTest`
  Expected: PASS (`BridgeClientTest` and `SetupHttpServerTest` green).

- [ ] **Step 5: Commit**
  ```bash
  git add app/src/
  git commit -m "feat(android): implement loopback setup server, Termux launcher, WebSocket client, and keep-alive service"
  ```

---

### Task 6: Concurrent Multi-Session State Reducer & ViewModel

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/state/ChatState.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/state/TermuxAgyViewModel.kt`
- Test: `/home/mukti/Projects/TermuxAgyMobile/app/src/test/java/com/mukutist/termuxagy/ui/state/BridgeReducerTest.kt`

**Interfaces:**
- Consumes: `BridgeClient`, `SetupHttpServer`, `TermuxIntentLauncher`, `SettingsStore`, `WireModels`.
- Produces:
  - `ChatState` pure reducer `reduceBridgeEvent(state: AppUiState, event: WsServerEvent): AppUiState`
  - `ChatSessionState(sessionId, title, cwd, status, items, activeToolIds, pendingPermissions, modelId, thoughtLevel, executionMode, usedTokens, contextLimit)`
  - `TermuxAgyViewModel`: `uiState: StateFlow<AppUiState>`, actions (`selectSession`, `createNewSession`, `forkSession`, `sendPrompt`, `cancelTurn`, `updateModelAndEffort`, `updateMode`, `replyPermission`, `browseFolder`, `wakeBridge`, `refreshUsageAndModels`).

- [ ] **Step 1: Write failing unit tests in `BridgeReducerTest.kt`**
  - `backgroundSessionEventsDoNotPolluteActiveChat`: With Session A active in viewport (`activeSessionId = "A"`), dispatch `step.delta` and `step.tool` for Session B and `permission.request` for Session B -> assert Session A's `items` remain untouched, Session B's `status == WAITING_PERMISSION`, drawer badge counts update, and `backgroundAlertBanner` points to Session B.
  - `sessionReplayRestoresMissedTurnAfterBackgrounding`: Dispatch `session.replay` with partial text delta + active tool + pending permission -> assert Session B reconstructs consistent timeline without duplicating messages.
  - `modelCatalogGroupsFamiliesAndEfforts`: Parse `availableModels` / `configOptions` into grouped `ModelFamilyOption` + `EffortOption` lists matching `RustGravity`.

- [ ] **Step 2: Run unit tests to verify failure**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile && ./gradlew --no-daemon testDebugUnitTest`
  Expected: FAIL (`ChatState` / `BridgeReducerTest` target missing).

- [ ] **Step 3: Implement `ChatState.kt` and `TermuxAgyViewModel.kt`**
  Keep state reduction as pure immutable functions in `ChatState.kt` for deterministic testing, while `TermuxAgyViewModel.kt` coordinates coroutines, initial bridge health polling (`127.0.0.1:49220/health`), auto-reattach on WebSocket reconnect, photo URI compression to JPEG base64 (`<= 1280px` longest edge), and `@file` / `/` suggestions.

- [ ] **Step 4: Run unit tests to verify pass**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile && ./gradlew --no-daemon testDebugUnitTest`
  Expected: PASS.

- [ ] **Step 5: Commit**
  ```bash
  git add app/src/
  git commit -m "feat(android): implement multi-session state reducer and ViewModel"
  ```

---

### Task 7: Jetpack Compose UI Screens (RustGravity Mobile Experience)

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/components/MarkdownRenderer.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/components/ComposerBar.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/components/ChatTimeline.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/screens/SetupOnboardingSheet.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/screens/DrawerContent.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/screens/WorkspacePickerDialog.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/ui/screens/InspectorAndSettingsModals.kt`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/java/com/mukutist/termuxagy/MainActivity.kt`

**Interfaces:**
- Consumes: `TermuxAgyViewModel`, `ChatState`, `Theme.kt`.
- Produces: Complete single-activity Compose UI with Edge-to-Edge IME padding (`imePadding()`), TopAppBar, Left `ModalNavigationDrawer`, Chat Timeline, Interactive Permission Cards, `@`/`/` autocomplete overlays, Model+Effort & Mode BottomSheets, Inspector Sheet, Settings/Quota/Token Analytics Modal, and Onboarding Pairing modal.

- [ ] **Step 1: Implement `MarkdownRenderer.kt` and `ChatTimeline.kt`**
  Render headings, bold, italic, inline code pills (`#161922`), clickable links, bullet lists, fenced code blocks with language badge + 1-tap Clipboard Copy, collapsible Thinking accordions, expandable Tool Execution cards (icon + command + status + stdout/stderr monospace block + Copy), and amber-bordered Permission Request cards (`Allow Once`, `Allow Always`, `Deny`).

- [ ] **Step 2: Implement `ComposerBar.kt`, `DrawerContent.kt`, `WorkspacePickerDialog.kt`**
  - `ComposerBar`: Model+Effort pill + Execution Mode pill, `+` menu (`Attach Photo` via `PickVisualMedia`, `@ File` workspace trigger), `/` slash command popup, image preview chip row, expandable multiline input, Send / Stop button.
  - `DrawerContent`: Search box, `+ New Chat`, Workspace card opening `WorkspacePickerDialog` (`$HOME` and `/sdcard` browsing), conversations list with live multitasking badges (`● Running`, `! Approval`, `Idle`) and long-press `Fork Conversation`, Quota pill & Settings button.

- [ ] **Step 3: Implement `SetupOnboardingSheet.kt`, `InspectorAndSettingsModals.kt`, and `MainActivity.kt`**
  - `SetupOnboardingSheet`: 1-tap Copy setup command (`curl -fsSL http://127.0.0.1:<actualPort>/install.sh | sh`) + **"Open Termux"** button + live connection status indicator (`Waiting for bridge...`), plus `auth_required` prompt card with copyable `agy login` instruction if Termux `agy` is signed out.
  - `InspectorAndSettingsModals`: Context 1M token bar, active concurrent sessions quick-jump list, recent tool timeline; Settings modal with Bridge controls (`Wake Bridge`, Keep-Alive Foreground toggle, Copy manual restart command), Google Tier badge, 5h & Weekly Quota progress bars, and Token Analytics summary table.
  - `MainActivity`: Request `POST_NOTIFICATIONS` on Android 13+, bind `SetupHttpServer` only while disconnected/onboarding, host `TermuxAgyApp(viewModel)`.

- [ ] **Step 4: Verify compilation & all Android unit tests**
  Run: `cd /home/mukti/Projects/TermuxAgyMobile && ./gradlew --no-daemon testDebugUnitTest assembleDebug`
  Expected: `BUILD SUCCESSFUL`, all unit tests pass, `app-debug.apk` built cleanly.

- [ ] **Step 5: Commit**
  ```bash
  git add app/src/
  git commit -m "feat(android): build RustGravity-inspired Compose UI and multitasking workflows"
  ```

---

### Task 8: App Branding, Release APK Build, Live ADB Test on `Infinix_X6833B` & Final Verification

**Files:**
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/res/drawable/ic_launcher_foreground.xml`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/res/drawable/ic_launcher_background.xml`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml`
- Create: `/home/mukti/Projects/TermuxAgyMobile/app/src/main/res/mipmap-anydpi-v26/ic_launcher_round.xml`
- Create: `/home/mukti/Projects/TermuxAgyMobile/README.md`
- Output: `/home/mukti/Projects/TermuxAgyMobile/dist/TermuxAgyMobile-v0.1.0-debug.apk` & `SHA256SUMS`

**Interfaces:**
- Produces: Installable debug/release APKs, live on-device smoke verification log on `Infinix_X6833B`, clean README documenting architecture & setup.

- [ ] **Step 1: Add adaptive launcher icon and write `README.md`**
  Vector icon (`#050608` dark background + `#3B82F6` blue terminal/spark emblem) + concise README explaining setup & architecture.

- [ ] **Step 2: Run full test suites and build Debug + Release APKs**
  Run:
  ```bash
  cd /home/mukti/Projects/TermuxAgyMobile
  cargo test --manifest-path daemon/termux-agy-bridge/Cargo.toml
  ./scripts/build-bridge.sh
  ./gradlew --no-daemon testDebugUnitTest assembleDebug assembleRelease
  ```
  Expected: 0 test failures across Rust & Kotlin suites; APKs signed/verified cleanly into `dist/`.

- [ ] **Step 3: Install APK on connected `Infinix_X6833B` and smoke-test live**
  Run `adb install -r app/build/outputs/apk/debug/app-debug.apk` and launch `com.mukutist.termuxagy/.MainActivity`. Guide/verify Termux pairing command in Termux on device, run live bridge health/status/models check, verify concurrent chat turn + `Request Review` approval + switch app & resume!

- [ ] **Step 4: Commit final build assets/README**
  ```bash
  git add README.md app/src/main/res/
  git commit -m "chore: add adaptive launcher icon, README, and release verification"
  ```
