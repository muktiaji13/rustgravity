# RustGravity Antigravity UX Parity Design (v0.2.3)

- **Status:** Proposed (Pending Operator Approval)
- **Date:** 2026-12-27
- **Scope:** Sidebar running/unread/age state machine, Antigravity-style grouped tool & continuous progress timeline in chat, separated composer queue panel with Edit/Trash + draft stash safety, and Undo turn synchronization fixes.

---

## 1. Intent and Why

Today RustGravity has two main UX gaps compared to Antigravity IDE (reference screenshot: `media_1798360588521_12a7b428.jpg`):
1. **Conversations feel stalled or disconnected while running:** In `v0.2.2`, sidebar items show only a static timestamp and chat steps disappear/pause between tool calls, making users unsure whether an active task is still running. Even in the uncommitted `v0.2.3` WIP, chat lacks a continuous elapsed timer and still renders every thinking/tool step as heavy bordered cards (`rg-step-card`) instead of Antigravity's clean grouped activity rows (`Worked for ...` -> `Explored files, ran commands` -> `Analyzed` / `Ran` / `Edited`), and the sidebar lacks a blue unread indicator for background-completed conversations.
2. **Queue and Undo lack clean separation & draft safety:** Queued prompts currently live inside `.rg-composer-box` as simple chips with only a close (`×`) button instead of a dedicated separated panel above the chat input box with Edit + Trash actions, and pulling an undone or queued prompt into `#composer-input` must not overwrite or concatenate onto an existing unsent draft.

### Goals
- Match Antigravity's **sidebar conversation indicators**: animated loading icon while running, solid blue unread dot when completed in the background and not yet opened, and live-ticking relative age (`now`, `1m`, `4h`, `6d`, `2w`, `3mo`, `1y`) once opened and idle.
- Match Antigravity's **grouped activity timeline** in chat: replace individual giant bordered step boxes with collapsible `Worked for ...` / phase-grouped flat rows (`Analyzed`, `Ran`, `Edited`, `Created`, `Searched`, `Thought`), plus a continuous active spinner + live elapsed timer across every pause/step transition while a turn is running.
- Move the **Queue UI** into a dedicated `.rg-queue-panel` separated above `.rg-composer-box`, with **Edit** (moves full text back to `#composer-input` and removes from queue) and **Trash** (deletes from queue) buttons on the right of each row.
- Keep **Undo** restricted to sent turns (either running or completed), restoring the full prompt to `#composer-input` while stashing any pre-existing unsent draft safely (never concatenating/stacking text) and fixing the 0-byte `transcript.jsonl` IDE fallback bug on Turn 1 undo.

### Non-Goals & Anti-Goals
- **Non-Goal:** Full syntax-highlighted diff/editor inside chat tool rows (tool details expand cleanly inline or open in the existing Right Side Panel).
- **Anti-Goal:** Running background CSS animations or periodic polling timers when no conversation is active that burn CPU on the target Intel Celeron N4020 (all live 1s elapsed timers run strictly while at least one turn is in-flight; the 30s sidebar relative-age refresher updates text nodes in-place without DOM rebuilds).

---

## 2. Constraints

- **Target Hardware:** Intel Celeron N4020 (2C/2T, 7.6 GiB RAM), zero-framework TypeScript + CSS frontend inside Tauri v2 (`webkit2gtk-4.1` on Linux, WebView2 on Windows).
- **Build Layout:** All `cargo` commands must run via `./scripts/env-hdd.sh` so build artifacts stay on `/mnt/hdd`.
- **XSS / DOM Safety:** All user text, tool arguments, filenames, and outputs remain escaped via `escapeHtml` / `renderSafeMarkdown`.
- **Existing Test Continuity:** Preserve existing DOM/action hooks (`data-step-key`, `data-step-status-key`, `data-action="inspect-step-task"`, `#live-turn-progress-bar`, `#live-turn-progress-label`, `.rg-permission-card`, `data-action="undo-turn"`, `data-action="remove-queued"`).

---

## 3. Approaches Considered

### Approach 1: Incremental Semantic Grouping + Pure State Reducers in Existing Zero-Framework Shell (Selected)
- **How it works:** Extend `AppState` in `src/state.ts` with `unreadByConv`, `turnStartedAtByConv`, `draftByConv`, and `stashedDraftsByConv` (LIFO stack). Group contiguous non-response steps inside `src/ui/chat.ts` into flat Antigravity-style activity blocks, separate `.rg-queue-panel` above `.rg-composer-box` in `src/ui/composer.ts`, update `src/ui/sidebar.ts` with icon-only running/unread/age states, and fix the 0-byte CLI rollback check in `src-tauri/src/antigravity_sync.rs`.
- **Tradeoffs:** Minimal diff surface, preserves `StreamBatcher` incremental DOM patching and ~100–160 MB RAM footprint without introducing a virtual DOM or framework.
- **Why selected:** Fits RustGravity's zero-framework architecture and Celeron N4020 performance budget directly.

### Approach 2: Full Virtual DOM Migration (Rejected)
- **How it works:** Introduce Preact/Solid/Lit for reactive chat/sidebar components.
- **Tradeoffs:** Cleaner component diffing, but adds bundler/runtime complexity and rewrites 3,300+ lines of tested vanilla TS handlers in `src/main.ts` without user benefit.

---

## 4. Detailed Component Design

### 4.1 Sidebar Indicators & Live Relative Age
- **Files:** `src/state.ts`, `src/ui/sidebar.ts`, `src/ui/icons.ts`, `src/main.ts`, `src/styles/app.css`.
- **State:**
  - `inFlightByConv: Record<string, boolean>` (already exists)
  - `unreadByConv: Record<string, boolean>` (new)
    - Set `unreadByConv[convId] = true` when `turn_finished` completes (`SUCCESS` or `ERROR`, and not undone) while `convId !== state.activeConversationId`.
    - Clear `unreadByConv[convId] = false` when `selectConversation(convId)` opens it or when a new turn starts in it.
- **Status Slot Precedence (`renderConversationRow`):**
  1. **Running (`isRunning`):** Render an animated icon-only spinner matching Antigravity (`<span class="rg-conv-running" title="Conversation is running" aria-label="Running">...</span>` with an animated SVG/CSS loader). Add `.is-running` on `.rg-conv-item`.
  2. **Completed & Unread (`!isRunning && isUnread`):** Render `<span class="rg-conv-unread-dot" title="Completed (unread)" aria-label="Unread completion"></span>` (a 7px solid `var(--accent-blue)` circle).
  3. **Opened & Idle:** Render `<span class="rg-conv-age" data-age-ts="${conv.updated_at_ms}">${formatRelativeAge(conv.updated_at_ms)}</span>`.
- **`formatRelativeAge(timestampMs, nowMs)` Units:**
  - `< 60s`: `"now"`
  - `< 60m`: `"${mins}m"`
  - `< 24h`: `"${hours}h"`
  - `< 7d`: `"${days}d"`
  - `< 30d`: `"${weeks}w"` (`Math.floor(days / 7)`)
  - `< 365d`: `"${months}mo"` (`Math.floor(days / 30)`)
  - `>= 365d`: `"${years}y"` (`Math.floor(days / 365)`)
- **Live Relative Age Tick:** A single 30s `setInterval` updates only `.rg-conv-age[data-age-ts]` `textContent` in place when visible (no full re-render), so `"now"` advances naturally to `"1m"`, `"2m"`, etc.

### 4.2 Antigravity-Style Chat Activity Timeline & Continuous Progress
- **Files:** `src/ui/chat.ts`, `src/main.ts`, `src/styles/app.css`, `src/state.ts`.
- **Activity Grouping:**
  - Inside `renderTurn`, contiguous runs of `thinking`, `tool`, and `permission-denied` steps are grouped into `.rg-activity-group` blocks instead of stacked bordered cards.
  - Each group has:
    - Outer collapsible `<details class="rg-activity-group">` (open while turn is running or `conversation_steps === "verbose"`, collapsed with summary when finished in default mode).
    - Summary header:
      - While running: `[spinner]` + `Working for <elapsed>` (live `#live-turn-elapsed` node updated every 1s while in-flight) + dynamic phase title (e.g. `Exploring files, running commands`).
      - When finished: `Worked for <duration>` (or `Worked` / `<N> steps` when duration is unavailable) + dynamic phase summary (`Explored files, ran commands`, `Thought & edited files`, etc.).
  - **Semantic Step Rows (`.rg-step-row`):**
    - Each `tool` / `thinking` / `permission-denied` step renders as a flat, borderless 1-line `<details class="rg-step-row">` (no outer card box or noisy `done` badge):
      - `read_file` / `view_file` -> `Analyzed` + compact extension badge (`ts`, `rs`, `md`, etc.) + basename + optional `#Lstart-end` (`title` holds full path).
      - `run_command` -> `Ran` + `toolSummary` or truncated command line.
      - `edit_file` / `replace_file_content` / `multi_replace_file_content` -> `Edited` + extension badge + basename.
      - `write_file` / `write_to_file` -> `Created` + extension badge + basename.
      - `list_dir` -> `Listed` + folder name.
      - `grep_search` / `find_by_name` -> `Searched` + pattern/query.
      - `search_web` / `read_url_content` -> `Searched web` / `Read` + query/URL.
      - `invoke_subagent` / `manage_subagents` -> `Subagent` + role/action.
      - `thinking` -> `Thought` (or `Thinking...` while active, plus `for Xs` if `duration_seconds` present).
      - `permission-denied` -> `Blocked: <tool_name>` with amber indicator.
    - Expanding a row reveals `.rg-step-body` (with `[data-step-key="${domKey}"]` so `StreamBatcher` keeps streaming tool output/thinking text in place!) plus an `Inspect Output` action (`data-action="inspect-step-task"`) for tool steps.
- **Continuous Progress Bar (`#live-turn-progress-bar`):**
  - Rendered continuously at the bottom of `.rg-assistant-block` whenever `isTurnRunning` is true (even before step 1 arrives, during pauses between `done` steps, and after intermediate commentary), showing `[spinner]`, `#live-turn-progress-label` (`describeLiveTurnProgress(turn)`), and live `#live-turn-elapsed` (`0s`, `14s`, `1m 5s`).
  - A shared 1s timer starts only when at least one conversation is in-flight and stops immediately when idle.
  - While `isTurnRunning` is true, `Copy` and final token/age metadata in `.rg-turn-footer` remain hidden so the turn never looks finished prematurely.

### 4.3 Separated Queue Panel, Per-Conversation Drafts & Draft Stash Safety
- **Files:** `src/ui/composer.ts`, `src/state.ts`, `src/main.ts`, `src/styles/app.css`.
- **Layout:**
  - Move queue rendering out of `.rg-composer-box` into a dedicated `.rg-queue-panel` positioned above `.rg-composer-box` inside `.rg-composer-wrap`.
  - Each row (`.rg-queue-item`) shows `#<index>` + wrapped/clamped prompt preview on the left and two icon buttons on the right (`.rg-queue-item-actions`):
    - **Edit** (`ICONS.edit`, `data-action="edit-queued"`, `data-queue-idx="${idx}"`): removes item `idx` from `queuedPromptsByConv[convId]` and moves its full text into `#composer-input`.
    - **Trash** (`ICONS.trash`, `data-action="remove-queued"`, `data-queue-idx="${idx}"`): removes item `idx` from `queuedPromptsByConv[convId]`.
- **Per-Conversation Composer Drafts (Builder Call):**
  - Replace the single global `draftText` variable in `src/main.ts` with `draftByConv: Record<string, string>` inside `AppState` (plus `pendingNewDraft: string` when `activeConversationId === null`).
  - Switching conversations (`selectConversation`) keeps each conversation's draft isolated so typing in Conversation A never leaks into Conversation B or gets stashed into `convB` when clicking Undo/Edit Queue there.
  - Creating a new conversation while `activeConversationId === null` transfers `pendingNewDraft` into `draftByConv[newConvId]` and clears `pendingNewDraft`; deleting a conversation cleans up its `draftByConv`, `stashedDraftsByConv`, `unreadByConv`, and `turnStartedAtByConv` entries.
- **Draft Stash Stack (`stashedDraftsByConv: Record<string, string[]>`, Builder Call):**
  - Applies whenever **Edit Queue** or **Undo** moves a prompt into `#composer-input` while the current conversation's draft has non-empty text (that differs from the incoming prompt):
    - Push the existing unsent draft onto `stashedDraftsByConv[convId]` (avoiding duplicate consecutive entries if top of stack equals the draft) so multiple sequential Edits/Undos never overwrite an earlier stashed draft and never concatenate two prompts together inside `#composer-input`.
    - Load ONLY the target prompt (full queued text or undone turn text) into `#composer-input` and focus with cursor at the end.
  - When `stashedDraftsByConv[convId]` has at least one saved draft, render a compact 1-line `.rg-draft-stash-bar` inside `.rg-composer-box` above the textarea showing the top saved draft preview (and count when `> 1`, e.g. `Saved draft (2): "..."`) with:
    - **Restore** (`data-action="restore-stashed-draft"`): pops the top saved draft into `#composer-input` (if `#composer-input` is currently non-empty and differs, pushes the current draft onto the stack first so Restore is a safe swap).
    - **Discard** (`data-action="dismiss-stashed-draft"`): drops the top saved draft (and clears the bar when stack becomes empty).

### 4.4 Undo Sent Turns & Rust Rollback Fix
- **Files:** `src/ui/chat.ts`, `src/main.ts`, `src-tauri/src/antigravity_sync.rs`, `src-tauri/src/commands.rs`.
- **Frontend:**
  - Keep `Undo` (`data-action="undo-turn"`) strictly on sent turns (both currently running and already finished) — placed visibly on the user message row (`.rg-user-msg-actions` on hover/focus) as well as `.rg-turn-footer` so users can undo directly from the sent message bubble without scrolling past long tool lists.
  - Clicking `Undo` stops active generation (without auto-dispatching queued prompts), invokes `undoConversationTurn`, truncates from that turn onward, and routes the restored prompt through `restorePromptOnUndo` (stashing any existing unsent composer draft safely).
- **Backend Fix (`src-tauri/src/antigravity_sync.rs`):**
  - In `load_brain_transcript_from_dirs`, do not blindly skip `antigravity-cli/.../transcript.jsonl` when `meta.len() == 0`. Compare its `mtime_ms` (and CLI SQLite `db_max_step`) against any IDE `antigravity/` file; if the CLI transcript is at least as recent and empty (or CLI DB has `MAX(idx) == NULL` after Turn 1 rollback), return an empty `Transcript` rather than falling back to the stale IDE transcript and resurrecting Turn 1.

---

## 5. Verification Plan
- **Frontend Unit & UI Tests (`npx vitest run`):**
  - `src/core.test.ts`: `formatRelativeAge` across `now`, `m`, `h`, `d`, `w`, `mo`, `y`; `editQueuedPrompt`, `restorePromptOnUndo`, and LIFO `stashedDraftsByConv` swap/discard without concatenation; `draftByConv` isolation; `unreadByConv` lifecycle.
  - `src/ui.test.ts`: sidebar running icon vs blue unread dot vs relative age after opening; grouped Antigravity tool rows (`Analyzed`, `Ran`, `Edited`) and continuous live elapsed progress; separated `.rg-queue-panel` above `.rg-composer-box` with Edit + Trash actions, full-text roundtrip, and stashed draft stack restore/discard; Undo on running & completed turns.
- **Rust Backend Tests (`./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml`):**
  - Add regression test in `antigravity_sync.rs` verifying Turn 1 undo (0-byte CLI `transcript.jsonl` + empty CLI `steps` table) does not fall back to an existing IDE `transcript.jsonl`.
- **Production Build Check:** `./scripts/env-hdd.sh npm run build` + offer/run `./scripts/install-local.sh` if approved.
