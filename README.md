<div align="center">

<img src="docs/images/icon.png" alt="RustGravity logo" width="84" height="84" />

# RustGravity

**A lightweight, cross-platform Rust UI frontend powered by Google's Antigravity CLI (`agy`) backend.**

Built with **Rust + Tauri v2** and a zero-framework Vanilla TypeScript dark matte interface for **Linux** and **Windows**.

[![Latest Release](https://img.shields.io/github/v/release/muktiaji13/rustgravity?style=flat-square&color=3b82f6&label=release)](https://github.com/muktiaji13/rustgravity/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0--or--later-22c55e?style=flat-square)](LICENSE)
[![Platform: Linux | Windows](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-8b5cf6?style=flat-square)](#download--install)
[![Website](https://img.shields.io/badge/website-rustgravity.mukutist.my.id-0ea5e9?style=flat-square)](https://rustgravity.mukutist.my.id/)

[**Website**](https://rustgravity.mukutist.my.id/) · [**Download v0.2.1**](https://github.com/muktiaji13/rustgravity/releases/latest) · [**RAM Comparison**](#ram--resource-comparison) · [**Features**](#features) · [**Install**](#download--install) · [**FAQ**](#faq)

<br/>

<img src="docs/images/rustgravity-ui.png" alt="RustGravity custom Rust UI desktop frontend for Google Antigravity CLI (agy)" width="100%" />

</div>

> **Attribution & Ownership Notice:** Only the graphical frontend shell (**RustGravity**) is authored by Mukti (`GPL-3.0-or-later`). The underlying AI agent harness, models, authentication, quota, and Remote Control service belong entirely to **Google Antigravity (`agy` CLI)**. RustGravity is an independent, unofficial third-party client and is not affiliated with or endorsed by Google.

---

## RAM & Resource Comparison

Why wrap `agy` in Rust + Tauri v2 instead of running an Electron desktop shell?

| Metric | Antigravity Desktop (Electron) | RustGravity (Rust + Tauri v2) |
| --- | --- | --- |
| **Idle RAM Usage** | `> 1,000 MB (> 1 GB)` | `~100-160 MB` (~6-10x lower) |
| **Idle Background CPU** | Periodic background activity | `~0%` (0 polling timers) |
| **Rendering Engine** | Bundled Chromium | OS Native WebView (`WebKitGTK 4.1` / `Edge WebView2`) |
| **Installer Size** | `~100-250 MB` | `~3.4-5.5 MB` (`.exe`, `.deb`, `.tar.gz`) |
| **Frontend Stack** | Full Electron / JS runtime | Zero-framework Vanilla TypeScript |

*Numbers reflect typical idle UI footprint on Linux desktop hardware (such as Intel Celeron N4020, 8 GB RAM) versus standard Electron-based Antigravity desktop builds.*

---

## What is RustGravity?

**RustGravity** is an open-source, low-overhead **Rust UI** desktop client built specifically for Google's official **Antigravity CLI (`agy`)**. Instead of bundling a heavy Chromium/Electron runtime, RustGravity uses **Tauri v2** with your operating system's native WebView (**WebKitGTK 4.1** on Linux and **Edge WebView2** on Windows 10/11).

The result is a fast, crisp **Antigravity CLI** desktop experience designed to stay responsive even on modest dual-core laptops (such as Intel Celeron N4020 + 8 GB RAM), dropping idle memory from `> 1 GB` down to **`~100-160 MB`** with **`0` background polling timers**.

---

## Features

### Lightweight Rust + Tauri v2 Architecture
- **Native OS WebView:** Uses `webkit2gtk-4.1` on Linux and pre-installed WebView2 on Windows 10/11 for tiny installers (`~3.4-5.5 MB` for `.exe`/`.deb`/`.tar.gz`) and low RAM consumption.
- **Warm Multi-Turn `agy` Session Manager:** Maintains at most one warm `agy --input-format stream-json --output-format stream-json` process with a 5-minute idle auto-reaper and `requestAnimationFrame`-batched token streaming.
- **HDD-First Storage Layout:** Keeps Cargo `target/` build caches (`scripts/env-hdd.sh`) and local transcript metadata on `/mnt/hdd` when available so small root SSDs and `tmpfs` `/tmp` mounts stay clean.

### Antigravity 2.0 Dark Matte UI
- **Monochrome SVG Interface:** Clean, distraction-free dark matte aesthetic (`#050608`) with crisp monochrome SVG icons (zero emoji clutter as of `v0.1.3`).
- **Auto-Sync Local Antigravity Data:** Automatically imports local Antigravity projects, conversations, and transcripts so your existing `agy` workflow carries straight into RustGravity.
- **Organized Sidebar:** `+ New Conversation`, instant conversation/project search filter, **Pinned Conversations** with relative age & workspace badges, and collapsible **Projects** tree.
- **Rich Streaming Output:** XSS-safe Markdown rendering (DOMPurify + marked), syntax-aware code blocks with `@` quote and `Copy`, collapsible **Thinking** and **Tool Call** cards, and inline **Permission Review** cards (*Approve Accept Edits* / *Approve Turn Turbo*).

### Floating Pill Composer, Model Menu & Token Analytics
- **Grouped Model & Thinking Effort Menu:** Antigravity-style popover that groups models (`Gemini Neon`, `Gemini Carbon`, `Gemini Helium`, `Gemini Hydrogen`, `Claude Opus 5.5`, `Claude Sonnet 5.5`, grouped `Orchestrator >`) with cascading **Thinking effort** submenus and an instant cached **Usage** hover card (`Weekly limit`, `5h limit`, circular quota rings).
- **Full Antigravity Settings & Clickable Account Profile:** Includes `General`, `Application` (Prevent sleep via `systemd-inhibit`, Remote Control hostname & QR badge), `Appearance` (Light/Dark/System themes, presets, fonts, step verbosity), `Shortcuts` search, `Notifications` (desktop alerts + completion chime), `Models & Quota`, `Browser`, `Conversations` (`Rules`/`Skills`/`Plugins` with live toggles), and a clickable bottom-left **Profile Card** opening the **`Account`** panel (`Sign In` / `Sign Out`).
- **Structured Token Analytics Cards & Table:** Displays 24h and All-Time KPI cards alongside a formatted **Top Models Table** (`Direct I/O`, `Input`, `Output`, `Cache Read`, `Share %`, and one-click Markdown export).
- **Persistent Overview Card & Multi-Tab Right Side Panel:** Top-right header controls (`⋮` menu, persistent **`Overview`** panel, and docked **Right Side Panel** with **`Review`**, **`Files`**, **`Tasks`**, and **`Artifacts`** tabs). Live running agent commands appear automatically under **`Background Tasks`** and stream stdout/stderr in real time when clicked.
- **Smart Composer & Permissions:** File attachment (`+`), `@` workspace file autocomplete, FIFO follow-up queueing, slash commands (`/usage`, `/compact`, `/plan`, `/boost`, `/browser`, `/schedule`, `/clear`), and 4 execution modes (`Request Review`, `Accept Edits`, `Plan`, `Turbo`).

---

## Download & Install

Prebuilt cross-platform installers for **Linux** and **Windows** are published on the [GitHub Releases page](https://github.com/muktiaji13/rustgravity/releases/latest) (latest: **`v0.2.1`**):

| Platform | Package | Download | Size |
| --- | --- | --- | --- |
| **Linux (Ubuntu / Debian)** | `.deb` installer | [`RustGravity_0.2.1_amd64.deb`](https://github.com/muktiaji13/rustgravity/releases/download/v0.2.1/RustGravity_0.2.1_amd64.deb) | ~6.3 MB |
| **Linux (Universal)** | `.AppImage` | [`RustGravity_0.2.1_amd64.AppImage`](https://github.com/muktiaji13/rustgravity/releases/download/v0.2.1/RustGravity_0.2.1_amd64.AppImage) | ~84.4 MB |
| **Linux (Portable Binary)** | `.tar.gz` | [`rustgravity-0.2.1-linux-x86_64.tar.gz`](https://github.com/muktiaji13/rustgravity/releases/download/v0.2.1/rustgravity-0.2.1-linux-x86_64.tar.gz) | ~6.0 MB |
| **Windows 10 / 11 (x64)** | NSIS `.exe` installer | [`RustGravity_0.2.1_x64-setup.exe`](https://github.com/muktiaji13/rustgravity/releases/download/v0.2.1/RustGravity_0.2.1_x64-setup.exe) | ~3.7 MB |
| **Windows 10 / 11 (x64)** | `.msi` installer | [`RustGravity_0.2.1_x64_en-US.msi`](https://github.com/muktiaji13/rustgravity/releases/download/v0.2.1/RustGravity_0.2.1_x64_en-US.msi) | ~5.4 MB |
| **Checksums** | SHA-256 verification | [`SHA256SUMS.txt`](https://github.com/muktiaji13/rustgravity/releases/download/v0.2.1/SHA256SUMS.txt) | < 1 KB |

### Quick Install

**Debian / Ubuntu:**
```bash
sudo apt install ./RustGravity_0.2.1_amd64.deb
rustgravity
```

**Linux AppImage:**
```bash
chmod +x RustGravity_0.2.1_amd64.AppImage
./RustGravity_0.2.1_amd64.AppImage
```

**Windows 10 / 11:**
Download and run `RustGravity_0.2.1_x64-setup.exe` or `RustGravity_0.2.1_x64_en-US.msi`.

---

## Prerequisites

1. **Google Antigravity CLI (`agy`)** installed and authenticated:
   - **Linux / macOS:**
     ```bash
     curl -fsSL https://antigravity.google/cli/install.sh | bash
     agy
     ```
   - **Windows (PowerShell):**
     ```powershell
     irm https://antigravity.google/cli/install.ps1 | iex
     agy
     ```
2. **Runtime Libraries:**
   - **Linux (Arch / Nyarch):** `webkit2gtk-4.1`, `gtk3`, `librsvg`
   - **Linux (Ubuntu 24.04 / Debian 13+):** `libwebkit2gtk-4.1-0`, `libgtk-3-0`, `librsvg2-2`
   - **Windows 10 / 11:** Microsoft Edge WebView2 Runtime (pre-installed on modern Windows 10/11)

---

## Build from Source

```bash
git clone https://github.com/muktiaji13/rustgravity.git
cd rustgravity
npm install

# Run frontend unit & DOM tests (Vitest)
./scripts/env-hdd.sh npm test -- --run

# Run Rust backend unit & async session tests
./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml

# Build & install stripped release binary to ~/.local/bin/rustgravity
./scripts/install-local.sh
```

Cross-platform CI builds and release packages are automated in [`.github/workflows/ci.yml`](.github/workflows/ci.yml) and [`.github/workflows/release.yml`](.github/workflows/release.yml).

---

## FAQ

### What is RustGravity?
RustGravity is an unofficial, open-source **Rust UI** desktop shell for Google's **Antigravity CLI (`agy`)**, built with Tauri v2 to deliver a full graphical AI coding workspace with minimal RAM and CPU overhead.

### Is RustGravity affiliated with Google?
No. RustGravity is an independent community client licensed under GPL-3.0-or-later. Authentication, AI models, quotas, and the `agy` CLI harness belong entirely to Google Antigravity.

### Does RustGravity replace the `agy` CLI?
No. RustGravity wraps your existing authenticated `agy` binary using `stream-json` I/O, so you keep all official models, credentials, slash commands, and local Antigravity projects.

### How does RustGravity handle permissions?
RustGravity exposes four execution modes in the composer (**Request Review**, **Accept Edits**, **Plan**, **Turbo**) and renders inline **Permission Review** cards when `agy` pauses for confirmation.

---

## Project Links

- **Website:** [https://rustgravity.mukutist.my.id/](https://rustgravity.mukutist.my.id/)
- **Source Repository:** [https://github.com/muktiaji13/rustgravity](https://github.com/muktiaji13/rustgravity)
- **Releases & Changelog:** [https://github.com/muktiaji13/rustgravity/releases](https://github.com/muktiaji13/rustgravity/releases)
- **Report Issues:** [https://github.com/muktiaji13/rustgravity/issues](https://github.com/muktiaji13/rustgravity/issues)

---

## License

RustGravity's source code is licensed under **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)). Google Antigravity and `agy` remain the property of Google LLC under their respective terms.
