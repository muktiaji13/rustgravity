<div align="center">

# RustGravity

**A lightweight, cross-platform Rust UI frontend powered by Google's Antigravity CLI (`agy`) backend.**

Built with **Rust + Tauri v2** and a zero-framework Vanilla TypeScript dark matte interface for **Linux** and **Windows**.

[![Latest Release](https://img.shields.io/github/v/release/muktiaji13/rustgravity?style=flat-square&color=3b82f6&label=release)](https://github.com/muktiaji13/rustgravity/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0--or--later-22c55e?style=flat-square)](LICENSE)
[![Platform: Linux | Windows](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-8b5cf6?style=flat-square)](#download--install)
[![Website](https://img.shields.io/badge/website-GitHub%20Pages-0ea5e9?style=flat-square)](https://muktiaji13.github.io/rustgravity/)

[**Website**](https://muktiaji13.github.io/rustgravity/) · [**Download v0.1.3**](https://github.com/muktiaji13/rustgravity/releases/latest) · [**Features**](#features) · [**Install**](#download--install) · [**Build from Source**](#build-from-source) · [**FAQ**](#faq)

<br/>

<img src="docs/images/rustgravity-ui.png" alt="RustGravity — Custom Rust UI desktop frontend for Google Antigravity CLI (agy)" width="100%" />

</div>

> **Attribution & Ownership Notice:** Only the graphical frontend shell (**RustGravity**) is authored by Mukti (`GPL-3.0-or-later`). The underlying AI agent harness, models, authentication, quota, and Remote Control service belong entirely to **Google Antigravity (`agy` CLI)**. RustGravity is an independent, unofficial third-party client and is not affiliated with or endorsed by Google.

---

## What is RustGravity?

**RustGravity** is an open-source, low-overhead **Rust UI** desktop client built specifically for Google's official **Antigravity CLI (`agy`)**. Instead of bundling a heavy Chromium/Electron runtime, RustGravity uses **Tauri v2** with your operating system's native WebView (**WebKitGTK 4.1** on Linux and **Edge WebView2** on Windows 10/11).

The result is a fast, crisp **Antigravity CLI** desktop experience designed to stay responsive even on modest dual-core laptops (such as Intel Celeron N4020 + 8 GB RAM), dropping idle memory from `> 1 GB` down to **`~100–160 MB`** with **`0` background polling timers**.

---

## Features

### Lightweight Rust + Tauri v2 Architecture
- **Native OS WebView:** Uses `webkit2gtk-4.1` on Linux and pre-installed WebView2 on Windows 10/11 for tiny installers (`~3.5–5.7 MB` for `.exe`/`.deb`/`.tar.gz`) and low RAM consumption.
- **Warm Multi-Turn `agy` Session Manager:** Maintains at most one warm `agy --input-format stream-json --output-format stream-json` process with a 5-minute idle auto-reaper and `requestAnimationFrame`-batched token streaming.
- **HDD-First Storage Layout:** Keeps Cargo `target/` build caches (`scripts/env-hdd.sh`) and local transcript metadata on `/mnt/hdd` when available so small root SSDs and `tmpfs` `/tmp` mounts stay clean.

### Antigravity 2.0 Dark Matte UI
- **Monochrome SVG Interface:** Clean, distraction-free dark matte aesthetic (`#050608`) with crisp monochrome SVG icons (zero emoji clutter as of `v0.1.3`).
- **Auto-Sync Local Antigravity Data:** Automatically imports local Antigravity projects, conversations, and transcripts so your existing `agy` workflow carries straight into RustGravity.
- **Organized Sidebar:** `+ New Conversation`, instant conversation/project search filter, **Pinned Conversations** with relative age & workspace badges, and collapsible **Projects** tree.
- **Rich Streaming Output:** XSS-safe Markdown rendering (DOMPurify + marked), syntax-aware code blocks with `@` quote and `Copy`, collapsible **Thinking** and **Tool Call** cards, and inline **Permission Review** cards (*Approve Accept Edits* / *Approve Turn Turbo*).

### Floating Pill Composer, Modes & Analytics
- **Smart Composer:** File attachment (`+`), `@` `.gitignore`-aware workspace file autocomplete, FIFO follow-up message queueing, and configurable send key (`Enter` / `Ctrl+Enter`).
- **Slash Commands:** Built-in menu for `/usage`, `/compact`, `/plan`, `/boost`, `/browser`, `/schedule`, and `/clear`.
- **`/usage` Token & Quota Analytics:** View live server quota percentages alongside local token usage analytics directly inside the app.
- **Model, Effort & Permission Controls:** Live **Model + Effort** dropdown populated from `agy models`, plus 4 execution modes (`Request Review`, `Accept Edits`, `Plan`, `Turbo`).
- **In-App Code Sign-In & Remote Control:** Sticky auto-send sign-in bar for persistent `agy` authentication, plus management for `agy remote-control start | status | stop` and `--remote-control` directly from Settings.
- **Lazy Git Diff Drawer:** Inspect `git status` and `git diff` on demand inside a collapsible right-hand drawer without wasting idle CPU.

---

## Download & Install

Prebuilt cross-platform installers for **Linux** and **Windows** are published on the [GitHub Releases page](https://github.com/muktiaji13/rustgravity/releases/latest) (latest: **`v0.1.3`**):

| Platform | Package | Download | Size |
| --- | --- | --- | --- |
| **Linux (Ubuntu / Debian / BANYUX OS)** | `.deb` installer | [`RustGravity_0.1.3_amd64.deb`](https://github.com/muktiaji13/rustgravity/releases/download/v0.1.3/RustGravity_0.1.3_amd64.deb) | 4.3 MB |
| **Linux (Universal)** | `.AppImage` | [`RustGravity_0.1.3_amd64.AppImage`](https://github.com/muktiaji13/rustgravity/releases/download/v0.1.3/RustGravity_0.1.3_amd64.AppImage) | 80.4 MB |
| **Linux (Portable Binary)** | `.tar.gz` | [`rustgravity-0.1.3-linux-x86_64.tar.gz`](https://github.com/muktiaji13/rustgravity/releases/download/v0.1.3/rustgravity-0.1.3-linux-x86_64.tar.gz) | 5.5 MB |
| **Windows 10 / 11 (x64)** | NSIS `.exe` installer | [`RustGravity_0.1.3_x64-setup.exe`](https://github.com/muktiaji13/rustgravity/releases/download/v0.1.3/RustGravity_0.1.3_x64-setup.exe) | 3.4 MB |
| **Windows 10 / 11 (x64)** | `.msi` installer | [`RustGravity_0.1.3_x64_en-US.msi`](https://github.com/muktiaji13/rustgravity/releases/download/v0.1.3/RustGravity_0.1.3_x64_en-US.msi) | 4.9 MB |
| **Checksums** | SHA-256 verification | [`SHA256SUMS.txt`](https://github.com/muktiaji13/rustgravity/releases/download/v0.1.3/SHA256SUMS.txt) | 198 B |

### Quick Install

**Debian / Ubuntu / BANYUX OS:**
```bash
sudo apt install ./RustGravity_0.1.3_amd64.deb
rustgravity
```

**Linux AppImage:**
```bash
chmod +x RustGravity_0.1.3_amd64.AppImage
./RustGravity_0.1.3_amd64.AppImage
```

**Windows 10 / 11:**
Download and run `RustGravity_0.1.3_x64-setup.exe` or `RustGravity_0.1.3_x64_en-US.msi`.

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
   - **Linux (Ubuntu 24.04 / BANYUX OS / Debian 13+):** `libwebkit2gtk-4.1-0`, `libgtk-3-0`, `librsvg2-2`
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

## Comparison: Why a Custom Rust UI for `agy`?

| Metric | RustGravity (Rust + Tauri v2) | Typical Electron-based UI |
| --- | --- | --- |
| **Rendering Engine** | OS Native WebView (`WebKitGTK` / `WebView2`) | Bundled Chromium |
| **Idle Memory Usage** | `~100–160 MB` | `> 1 GB` |
| **Idle Background CPU** | `~0%` (zero polling timers) | Periodic background work |
| **Installer Size** | `~3.4–5.5 MB` (`.exe`, `.deb`, `.tar.gz`) | `~100–250 MB` |
| **Frontend Stack** | Zero-framework Vanilla TypeScript | Heavy JS framework bundles |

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

- **Landing Page (GitHub Pages):** [https://muktiaji13.github.io/rustgravity/](https://muktiaji13.github.io/rustgravity/)
- **Source Repository:** [https://github.com/muktiaji13/rustgravity](https://github.com/muktiaji13/rustgravity)
- **Releases & Changelog:** [https://github.com/muktiaji13/rustgravity/releases](https://github.com/muktiaji13/rustgravity/releases)
- **Report Issues:** [https://github.com/muktiaji13/rustgravity/issues](https://github.com/muktiaji13/rustgravity/issues)

---

## License

RustGravity's source code is licensed under **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)). Google Antigravity and `agy` remain the property of Google LLC under their respective terms.
