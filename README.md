# RustGravity

**RustGravity** (*by Mukti*) is a lightweight, cross-platform (**Linux** & **Windows**) desktop graphical client for Google's official **Antigravity CLI (`agy`)**, built with **Rust + Tauri v2** and a zero-framework Vanilla TypeScript dark matte UI.

> **Attribution & Ownership Notice:** Only the graphical frontend shell (`RustGravity`) is authored by Mukti (`GPL-3.0-or-later`). The underlying AI agent harness, models, authentication, quota, and Remote Control service belong entirely to **Google Antigravity (`agy` CLI)**. RustGravity is an independent, unofficial third-party client and is not affiliated with or endorsed by Google.

---

## Why RustGravity?

- **Low Memory & ~0% Idle CPU:** Uses the OS WebView (`webkit2gtk-4.1` on Linux, built-in Edge WebView2 on Windows 10/11) instead of bundling Electron/Chromium—dropping idle memory from `> 1 GB` down to `~100–160 MB` with `0` background polling timers and `rAF`-batched token streaming tailored for dual-core hardware (such as Intel Celeron N4020 + 8 GB RAM).
- **Familiar Antigravity 2.0 Dark Matte Workflow:**
  - **Sidebar:** `+ New Conversation`, search filter, **Pinned Conversations** with relative age & folder badges, and **Projects** workspace tree (`📁+`).
  - **Warm Multi-Turn Chat Engine:** Keeps at most one warm `agy --input-format stream-json --output-format stream-json` process active (`5`-minute idle auto-reaper), streaming Markdown, code blocks (`@` quote & `Copy`), collapsible **Thinking** and **Tool Call** cards, and inline **Permission Review** cards (*Approve Accept Edits* / *Approve Turn Turbo*).
  - **Floating Pill Composer:** File attachment (`+`), `@` `.gitignore`-aware workspace file autocomplete, `/` slash-command menu (`/compact`, `/plan`, `/boost`, `/browser`, `/schedule`, `/clear`), combined **Model + Effort** selector (live from `agy models`), **Execution Mode** selector (`Request Review`, `Accept Edits`, `Plan`, `Turbo`), and FIFO follow-up message queueing.
  - **Remote Control & Lazy Git Diff Drawer:** Manage `agy remote-control start | status | stop` and `--remote-control` directly from Settings, and inspect `git status` / `git diff` on demand in the collapsible right drawer.
- **HDD-First Storage Architecture:** Automatically keeps Cargo `target/` caches (`scripts/env-hdd.sh`) and local transcripts/metadata on `/mnt/hdd` when available so small root SSDs and `tmpfs` `/tmp` mounts stay clean.

---

## Prerequisites

1. **Google Antigravity CLI (`agy`)** installed and authenticated on your machine:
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

## Development & Local Build

```bash
# Run frontend unit & DOM tests (Vitest)
./scripts/env-hdd.sh npm test -- --run

# Run Rust backend unit & async session tests
./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml

# Build & install stripped release binary to ~/.local/bin/rustgravity
./scripts/install-local.sh
```

For cross-platform installers (`.deb` / `.AppImage` for Ubuntu 24.04 & BANYUX OS, and `.exe` / `.msi` for Windows 10/11), push to GitHub and download the artifacts produced by [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

---

## License

RustGravity's source code is licensed under **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)). Google Antigravity and `agy` remain the property of Google LLC under their respective terms.
