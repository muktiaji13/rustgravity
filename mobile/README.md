# RustGravity Mobile (Android · Termux)

Native Kotlin + Jetpack Compose mobile client (**RustGravity**) for Google Antigravity CLI (`agy`) running locally inside Android Termux, paired cleanly over loopback `127.0.0.1` to the Rust `termux-agy-bridge` ACP daemon while keeping your official Google Antigravity OAuth account.

## Architecture

```
+------------------------------------------+        Loopback HTTP/WS (127.0.0.1:49220)        +-------------------------------------+
| RustGravity Mobile (Kotlin / Compose UI) | <================================================> | termux-agy-bridge (Rust / Tokio)    |
| - Concurrent session drawer & unread dot |   Authorization Bearer Auth + /ws event stream     | - Spawns & manages `agy acp --stdio`|
| - Obsidian Dark UI + Blue /skill pills   |   /api/customizations & pure-Rust Skill Importer   | - Buffers up to 2000 events/session |
| - Worked groups, Queue, Undo, Error card |        OTP Loopback Pairing (127.0.0.1:49219)      | - Hardened Auto/Turbo sandbox guard |
| - KeepAliveService foreground WebSocket  | -------------------------------------------------> | - Parses `agy usage --json` & logs  |
+------------------------------------------+   GET /install.sh?s=<otp>, /bridge?s=<otp>         +-------------------------------------+
```

## Features

- **Google Account Parity & Selectable Text (`v0.3.2`):**
  - Settings **`Account`** tab + top **`Bridge & App`** summary card + Drawer account footer displaying Google OAuth avatar, display name, email, plan tier (`Refresh`, `Sign Out`, and in-app `Sign In` via `agy login --no-browser`).
  - Long-press text selection (`SelectionContainer`) across AI replies, code blocks, user messages, Worked thoughts, tool inputs/outputs, and permission cards, plus a direct `Copy` button on assistant replies.
- **Full Antigravity Skills, Rules, MCP & Easy Mobile Installer (`v0.3.1`):**
  - Autocomplete `/` anywhere in prompts across installed Skills (`~/.gemini/config/skills`, builtin, workspace `.gemini/skills`/`.agents/skills`) and ACP commands with scope badges.
  - **100+ Skill Manifest Capacity (`v0.3.1`):** Keeps Rules separate from the Skill/MCP manifest token budget (`20K` budget via `estimate_skill_manifest_tokens`), so 100+ installed skills register cleanly inside Antigravity CLI without premature truncation.
  - **Rules & MCP Servers Management (`v0.3.1`):** View, create, edit, and delete Antigravity Rules (`/api/rules/{preview,save,remove}`), inspect & manage configured MCP Servers (`/api/mcp/manage` scanning `mcp.json`, `mcp_config.json`, `config.json`), and read the built-in Indonesian **Panduan Skills, Rules & MCP** inside Settings.
  - **Fixed Embedded App Fonts (`v0.3.1`):** Bundles `Inter` (UI) and `JetBrains Mono` (code/logs/chips) inside APK resources so Android device/custom system fonts never override app typography.
  - Live blue `/skill` highlighting in the composer, interactive clickable blue skill pills in chat bubbles (`SKILL.md` formatted Markdown/Raw reader sheet), and `[skill](slashCommand;skill)` copy serialization.
  - **Add / Import Skill** directly from Android **Settings → Skills & Plugins**: pick `.zip` or `SKILL.md` from phone storage, install from Termux/`/sdcard` paths, or install from HTTPS GitHub URLs (guarded against Zip-Slip, symlinks, zip bombs, and SSRF).
- **Desktop RustGravity Parity UX:** Unified collapsible **`Worked`** cards combining thoughts + tool outputs with duration tracking, `update_steps` progress checklist, separated **Queue** panel (Edit / Delete) with draft stash, turn **Undo**, **Error Retry Card** (`Copy log` + `Retry`), and workspace-scoped sessions.
- **Execution Modes & Models:** `Request Review`, `Accept Edits`, hardened `Auto`, `Plan`, and `Turbo`, plus automatic handling for `Orchestrator (Neon)` / `Orchestrator (Carbon)` without sending invalid effort RPCs.
- **Hardened Loopback Security:** One-time pairing secret `?s=<otp>` on setup endpoints, `Authorization: Bearer` header on WebSocket upgrades, strict `cwd` canonicalization against permitted Termux/`/sdcard` roots, image count/MIME/size caps, and protected dotfile guards in `Auto` mode.

## Panduan Setup Termux Lengkap (Pengguna Android)

1. **Install Termux Resmi (WAJIB F-Droid atau GitHub Resmi):**
   - Pasang **Termux** dari [F-Droid](https://f-droid.org/packages/com.termux/) atau [GitHub Releases (`termux/termux-app`)](https://github.com/termux/termux-app/releases/latest).
   - **Jangan** memakai versi Google Play Store (sudah usang dan repositorinya sering gagal).
2. **Aktifkan Izin Storage Termux (Skip jika sudah pernah):**
   ```bash
   termux-setup-storage
   ```
   *(Lewati langkah ini bila sebelumnya sudah pernah menjalankan `termux-setup-storage` dan memberi izin).*
3. **Update Paket & Pasang Dependensi + `glibc`:**
   ```bash
   pkg update && pkg upgrade -y
   pkg install -y curl tar coreutils glibc-repo ca-certificates resolv-conf git unzip
   pkg install -y glibc
   grep -q atomics /proc/cpuinfo || pkg install -y qemu-user-aarch64
   ```
   > **Catatan:** Selama `pkg update && pkg upgrade -y`, jika muncul pertanyaan **Yes / No (`[Y/n]`)** atau prompt file konfigurasi `dpkg` (`[Y/I/N/O/D/Z]`), ketik **`Y`** lalu tekan **`Enter`**.
   > Baris `qemu-user-aarch64` disiapkan otomatis untuk HP ARM64 yang belum mendukung instruksi `LSE atomics` agar installer CLI tidak gagal.
4. **Download Otomatis Antigravity CLI (`agy`) di Termux:**
   ```bash
   curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh | bash
   ```
5. **Login Akun Google Antigravity:**
   - Jika setelah instalasi CLI `agy` langsung terbuka, selesaikan login Google di browser lalu ketik `/exit` (atau `Ctrl+C`), atau jalankan `agy login`.
6. **Hubungkan ke Aplikasi RustGravity Mobile:**
   - **Catatan penting:** Tombol biru utama **Copy & Open Termux** menyalin perintah pairing bridge lokal (`http://127.0.0.1:49219/install.sh?s=...`), yang membutuhkan `agy` sudah terpasang di Termux terlebih dahulu.
   - Jika belum menjalankan langkah 1–5 di atas, ketuk **Full Guide** di aplikasi lalu salin kotak **1-Klik Full Bootstrap** (sudah menggabungkan paket `glibc`, `qemu-user-aarch64` check, install `agy`, dan pairing bridge) lalu tempel ke Termux sekali saja.
   - Disarankan atur izin baterai **Termux** & **RustGravity** ke **Unrestricted / Tidak dibatasi** di Pengaturan Android agar proses background tidak dimatikan sistem.

## Build & Verification

### 1. Rust Bridge Daemon & ARM64 Binary

```bash
cargo test --manifest-path daemon/termux-agy-bridge/Cargo.toml
./scripts/build-bridge.sh
```

`build-bridge.sh` compiles `aarch64-linux-android` via Android NDK if present or a statically linked `aarch64-unknown-linux-musl` ELF via `rust-lld`, updating `app/src/main/assets/bin/arm64-v8a/termux-agy-bridge`.

### 2. Android Unit Tests & APKs

```bash
# Ensure JDK 17 is active on PATH / JAVA_HOME (for example: export JAVA_HOME="$HOME/.jdks/jdk-17")
./gradlew --no-daemon testDebugUnitTest assembleDebug assembleRelease
```

APKs are built under `app/build/outputs/apk/release/` (release uses R8 `isMinifyEnabled = true`, `isShrinkResources = true`). Set `TERMUXAGY_KEYSTORE`, `TERMUXAGY_KEYSTORE_PASSWORD`, `TERMUXAGY_KEY_ALIAS`, and `TERMUXAGY_KEY_PASSWORD` to sign with a release keystore; otherwise Gradle signs with its debug keystore.
