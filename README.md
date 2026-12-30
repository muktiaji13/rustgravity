<div align="center">

<img src="docs/images/icon.png" alt="RustGravity logo" width="84" height="84" />

<h1>RustGravity</h1>

<p><strong>Native Rust + Tauri v2 desktop architecture and source repository for Google Antigravity CLI (<code>agy</code>).</strong></p>

<p>Built around an asynchronous Rust <code>stream-json</code> session supervisor, OS WebView rendering, and a dependency-light Vanilla TypeScript UI for Linux and Windows.</p>

[![Latest Release](https://img.shields.io/github/v/release/muktiaji13/rustgravity?style=flat-square&color=3b82f6&label=release)](https://github.com/muktiaji13/rustgravity/releases/latest)
[![CI & Build](https://img.shields.io/github/actions/workflow/status/muktiaji13/rustgravity/ci.yml?branch=main&style=flat-square&label=ci)](https://github.com/muktiaji13/rustgravity/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0--or--later-22c55e?style=flat-square)](LICENSE)
[![Platform: Linux | Windows](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-8b5cf6?style=flat-square)](#download--install)
[![Website](https://img.shields.io/badge/website-rustgravity.mukutist.my.id-0ea5e9?style=flat-square)](https://rustgravity.mukutist.my.id/)

[**Project Site**](https://rustgravity.mukutist.my.id/) · [**Download v0.3.0**](https://github.com/muktiaji13/rustgravity/releases/latest) · [**Footprint**](#runtime--memory-footprint) · [**Architecture**](#system-architecture) · [**Repository Map**](#repository-layout) · [**Development**](#local-development--testing)

<br/>

<img src="docs/images/rustgravity-ui.png" alt="RustGravity Tauri v2 desktop workspace backed by Google Antigravity CLI (agy)" width="100%" />

</div>

> **Attribution & Scope Notice:** This repository contains only the graphical desktop client (**RustGravity**, authored by Mukti under `GPL-3.0-or-later`). The AI agent runtime, models, Google OAuth credentials, quota system, and Remote Control daemon belong entirely to **Google Antigravity (`agy` CLI)**. RustGravity is an independent third-party frontend and is not affiliated with or endorsed by Google.

---

## Runtime & Memory Footprint

For a visual feature tour, see [rustgravity.mukutist.my.id](https://rustgravity.mukutist.my.id/). Below is the engineering comparison and real `/proc/<pid>/smaps_rollup` measurement of **`RustGravity v0.3.0`** on Linux (`Intel Celeron N4020 @ 1.10GHz`, `8 GB RAM`, `WebKitGTK 4.1`):

| Layer / Metric | Antigravity Desktop (Electron) | RustGravity v0.3.0 (Rust + Tauri v2) |
| --- | --- | --- |
| **Process Model** | Bundled Chromium + Node workers | Single Rust binary + OS WebView + on-demand `agy` child |
| **Rust Core Process (`rustgravity`)** | N/A | **`65.9–88.1 MiB PSS`** (`93.3–152.9 MiB RSS`) |
| **Full Desktop UI Shell (+ WebKitGTK)** | `> 1,000 MB (> 1 GB)` typical idle | **`~238.1 MiB PSS`** (`~402.4 MiB RSS`, ~4x+ lower) |
| **Right Side Panel Delta** | Heavy bundled editor panes | **~0–2 MiB delta** (`237.7 MiB PSS` Viewer open) |
| **Active `agy` Child Session (×1)** | Persistent Electron backend workers | `+412.2 MiB PSS` while warm/active (auto-reaped after 5m idle) |
| **Idle CPU / Timers** | Background renderer timers | `~0%` idle background polling timers; event-driven IPC |
| **On-Disk / Installer Footprint** | `524 MB` `/opt/antigravity` (`~100–250 MB` pkg) | **`4.89 MiB` `.deb`** / **`6.30 MiB` `.tar.gz`** (`17.1 MiB` ELF binary) |
| **UI Stack** | Full Electron / React bundle | Zero-framework Vanilla TypeScript (`marked` + `dompurify` + `uqr`) |

### Verified `v0.3.0` Linux RAM Table (`/proc/<pid>/smaps_rollup`)

| Scenario (Intel Celeron N4020, 8 GB RAM) | UI Shell PSS | UI Shell RSS | `agy` Child PSS | Combined Total PSS (RSS) |
| --- | --- | --- | --- | --- |
| **Clean Idle** (zero history, 7s settle) | `281.9 MiB` | `446.0 MiB` | `0.0 MiB` | `281.9 MiB` (`446.0 MiB`) |
| **Loaded Workspace Idle** (22s settled, 1 warm `agy`) | `238.1 MiB` | `402.4 MiB` | `412.2 MiB` | `650.3 MiB` (`833.5 MiB`) |
| **Right Side Panel Open** (`Ctrl+P` Markdown Viewer) | `237.7 MiB` | `402.0 MiB` | `412.1 MiB` | `649.9 MiB` (`833.2 MiB`) |
| **Long-Settled UI Only** (post 5m `agy` idle reap, `v0.2.8` ref) | `296.6 MiB` (`65.9 MiB` Rust) | `352.3 MiB` (`93.3 MiB` Rust) | `0.0 MiB` | `296.6 MiB` (`352.3 MiB`) |

---

## System Architecture

RustGravity separates process supervision, local `.gemini` state discovery, and DOM rendering into two thin layers:

1. **Rust Backend (`src-tauri/src/`):**
   - **Multi-Task Stream-JSON Supervisor (`session.rs`, `protocol.rs`):** Maintains per-conversation warm `agy --input-format stream-json --output-format stream-json` worker handles in a concurrent `HashMap` (`max 2` idle sessions without evicting active turns), supports `--add-dir` & `--agent`, terminates entire process groups cleanly on Stop (`kill -s KILL -- -<pgid>` / `taskkill /T /F`), runs a 15s stall & dead-process watchdog (`TurnHeartbeat`), and upgrades provisional prompt titles to AI titles asynchronously.
   - **Universal Media & Child WebView (`media_viewer.rs`, `web_preview.rs`, `workspace.rs`):** Registers capability-tokenized `rgmedia://` (`http://rgmedia.localhost` on Windows) HTTP `Range` (`206`) streams for images/videos/audio/PDF, opens local `file://` links with `#L` highlights, manages an on-demand native Tauri child `WebView` (`Web` tab) auto-hidden under HTML overlays, and runs Git `stage`/`unstage`/`discard`/`commit` + Markdown export.
   - **Non-Blocking Bootstrap, Skills/MCP & Updater (`antigravity_sync.rs`, `agy_cli.rs`, `storage.rs`):** Opens UI immediately from local JSON indexes, reconciles read-only SQLite `conversation_summaries.db` and `brain/` transcripts, imports/creates/removes skills (`.zip` Zip-Slip & symlink guarded), manages plugins & MCP servers (`agy mcp`), checks/updates `agy` & server daemon inside Settings, and manages Linux `systemd-inhibit` sleep locks (`SleepInhibitorManager`).
2. **Vanilla TypeScript Frontend (`src/`):**
   - **Single-Store Reactive Shell (`main.ts`, `state.ts`, `ipc.ts`):** Routes Tauri IPC calls (`createTauriApiClient`), supports targeted slot re-renders, `Ctrl+P` Quick Open (`ui/quick_open.ts`), `Ctrl+F` In-Chat Search, image paste/drop attachments, Conversation Forking, and `requestAnimationFrame` delta batching via `StreamBatcher`.
   - **Security & Component Rendering (`markdown.ts`, `ui/`):** Sanitizes rendered Markdown via DOMPurify, intercepts `file://` links into the Universal Right Side Panel (`ui/right_viewer.ts`, `ui/right_panel.ts`) and `https://` links into Side Panel WebView or external browser, renders color-coded `+`/`-`/`@@` diffs, QR SVGs (`uqr`), and Amber Stall Recovery banners (`ui/sidebar.ts`, `ui/chat.ts`).

---

## Repository Layout

```text
RustGravity/
├── src-tauri/src/
│   ├── lib.rs                 # Tauri builder, AppContext setup, command handler registry & shutdown hook
│   ├── main.rs                # Desktop binary entrypoint
│   ├── commands.rs            # Async #[tauri::command] bridge exposed to src/ipc.ts
│   ├── media_viewer.rs        # Capability-tokenized rgmedia protocol & Range streaming + attachment store
│   ├── web_preview.rs         # On-demand native child WebView lifecycle & URL validation
│   ├── models.rs              # Shared serde structs (AppSettings, ViewerPayload, Updates, Analytics)
│   ├── agy_cli.rs             # agy CLI discovery, OAuth login/profile/avatar cache, Remote Control, sleep lock
│   ├── antigravity_sync.rs    # Read-only SQLite summary import, tail JSONL loader, token analytics, customizations
│   ├── session.rs             # Persistent/warm agy stream-json process lifecycle and turn execution
│   ├── protocol.rs            # NDJSON stream event parser and step normalization
│   ├── storage.rs             # Atomic JSON storage, path normalization, cache management
│   ├── workspace.rs           # Safe workspace file listing, git diff inspection, capped file preview reader
│   └── linux_env.rs           # Chroot/bwrap detection for D-Bus keyring fallback handling on Linux
├── src/
│   ├── main.ts                # Shell orchestration, IPC lifecycle, delegated events, keyboard shortcuts
│   ├── state.ts               # AppState definition, prompt queueing & stream transcript reducers
│   ├── ipc.ts                 # Typed ApiClient wrapper over @tauri-apps/api
│   ├── types.ts               # TypeScript mirrors of Rust serde structs
│   ├── markdown.ts            # Memoized marked + DOMPurify sanitizer
│   ├── stream_batcher.ts      # requestAnimationFrame delta batcher
│   ├── styles/                # Dark/Light CSS tokens and layout rules (tokens.css, app.css)
│   ├── core.test.ts           # Unit tests for Markdown XSS, batching, FIFO queue, analytics parser, QR URLs
│   ├── ui.test.ts             # JSDOM integration tests across Settings, Remote Control, Model menu, Overview
│   └── ui/
│       ├── sidebar.ts         # Pinned conversations, collapsible projects, search filter
│       ├── chat.ts            # Header controls, transcript steps, inline Permission Review banner
│       ├── composer.ts        # Floating pill composer, grouped model/effort submenu, mode & context popovers
│       ├── overview_panel.ts  # Persistent floating Overview card & live task aggregation
│       ├── right_panel.ts     # Resizable Right Side Panel (Review diff+git, Files, Tasks, Artifacts, Viewer, Web)
│       ├── right_viewer.ts    # Universal Markdown, line-highlighted code, image, video, PDF & Web stage renderer
│       ├── quick_open.ts      # Ctrl+P Workspace Quick-Open modal & Ctrl+F In-Chat Search bar
│       ├── diff_drawer.ts     # Re-export compatibility shim for right_panel.ts
│       ├── settings_modal.ts  # Settings parity UI, Account profile, Remote Control settings, Customizations
│       ├── token_analytics.ts # 24h & All-Time KPI cards + Top Models Markdown/HTML table
│       ├── qr.ts              # Zero-dependency SVG QR generator backed by uqr
│       ├── theme_audio.ts     # CSS variable presets, contrast/font runtime application, WebAudio chime
│       └── icons.ts           # Monochrome SVG icon set
├── scripts/
│   ├── env-hdd.sh             # Routes Cargo target & npm build temp dirs to external HDD when present
│   ├── install-local.sh       # Builds release binary and installs locally
│   └── package-release.sh     # Stages portable .tar.gz and Debian .deb packages with SHA256SUMS.txt
└── docs/                      # GitHub Pages landing site (rustgravity.mukutist.my.id)
```

---

## Download & Install

Prebuilt cross-platform packages are published under [GitHub Releases](https://github.com/muktiaji13/rustgravity/releases) (latest tag: **`v0.3.0`**):

| Platform | Format | Package | Size |
| --- | --- | --- | --- |
| **Linux (Ubuntu / Debian)** | `.deb` installer | [`RustGravity_0.3.0_amd64.deb`](https://github.com/muktiaji13/rustgravity/releases/download/v0.3.0/RustGravity_0.3.0_amd64.deb) | ~4.9 MiB |
| **Linux (Universal)** | `.AppImage` | [`RustGravity_0.3.0_amd64.AppImage`](https://github.com/muktiaji13/rustgravity/releases/download/v0.3.0/RustGravity_0.3.0_amd64.AppImage) | ~85 MB (CI) |
| **Linux (Portable Binary)** | `.tar.gz` | [`rustgravity-0.3.0-linux-x86_64.tar.gz`](https://github.com/muktiaji13/rustgravity/releases/download/v0.3.0/rustgravity-0.3.0-linux-x86_64.tar.gz) | ~6.3 MiB |
| **Windows 10 / 11 (x64)** | NSIS `.exe` | [`RustGravity_0.3.0_x64-setup.exe`](https://github.com/muktiaji13/rustgravity/releases/download/v0.3.0/RustGravity_0.3.0_x64-setup.exe) | ~4.0 MB (CI) |
| **Windows 10 / 11 (x64)** | `.msi` installer | [`RustGravity_0.3.0_x64_en-US.msi`](https://github.com/muktiaji13/rustgravity/releases/download/v0.3.0/RustGravity_0.3.0_x64_en-US.msi) | ~5.6 MB (CI) |
| **Checksums** | SHA-256 | [`SHA256SUMS.txt`](https://github.com/muktiaji13/rustgravity/releases/download/v0.3.0/SHA256SUMS.txt) | < 1 KB |

### Prerequisites

1. **Install and authenticate Google Antigravity CLI (`agy`):**
   - Linux / macOS: `curl -fsSL https://antigravity.google/cli/install.sh | bash && agy`
   - Windows (PowerShell): `irm https://antigravity.google/cli/install.ps1 | iex`
2. **Runtime libraries:**
   - **Ubuntu 24.04 / Debian 13+:** `libwebkit2gtk-4.1-0`, `libgtk-3-0`, `librsvg2-2`
   - **Arch Linux:** `webkit2gtk-4.1`, `gtk3`, `librsvg`
   - **Windows 10 / 11:** Microsoft Edge WebView2 Runtime

### Quick Install

```bash
# Ubuntu / Debian
sudo apt install ./RustGravity_0.3.0_amd64.deb
rustgravity

# AppImage
chmod +x RustGravity_0.3.0_amd64.AppImage
./RustGravity_0.3.0_amd64.AppImage
```

---

## Local Development & Testing

```bash
git clone https://github.com/muktiaji13/rustgravity.git
cd rustgravity
npm install

# Run frontend unit & JSDOM tests (Vitest)
./scripts/env-hdd.sh npm test -- --run

# Type-check & build production frontend bundle
./scripts/env-hdd.sh npm run build

# Run Rust backend unit & async session tests (requires webkit2gtk-4.1 dev headers on Linux)
./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml

# Build & install release binary locally
./scripts/install-local.sh
```

CI checks and cross-platform Tauri bundle builds are configured in [`.github/workflows/ci.yml`](.github/workflows/ci.yml) and [`.github/workflows/release.yml`](.github/workflows/release.yml).

---

## Contributing & Project Links

Pull requests and bug reports are welcome. Before opening a PR, run `npm test -- --run`, `npm run build`, and `cargo test --manifest-path src-tauri/Cargo.toml`.

- **Website:** [https://rustgravity.mukutist.my.id/](https://rustgravity.mukutist.my.id/)
- **Source Repository:** [https://github.com/muktiaji13/rustgravity](https://github.com/muktiaji13/rustgravity)
- **Releases & Changelog:** [https://github.com/muktiaji13/rustgravity/releases](https://github.com/muktiaji13/rustgravity/releases)
- **Issues & Bug Reports:** [https://github.com/muktiaji13/rustgravity/issues](https://github.com/muktiaji13/rustgravity/issues)

## License

RustGravity is licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)). Google Antigravity and `agy` remain the property of Google LLC under their respective terms.
