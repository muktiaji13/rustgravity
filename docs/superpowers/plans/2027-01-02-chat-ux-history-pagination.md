# Chat UX & History Pagination Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task natively with strict TDD (RED→GREEN→VERIFICATION).

**Goal:** Fix single-tilde `~...~` accidental strikethrough in Markdown, add paginated scroll-up lazy loading beyond the 2 MB / 60-turn limit while keeping initial chat compact, add a scroll-to-bottom button, add hover `Copy` on user chat bubbles, and require a centered confirmation dialog before `Undo`.

**Architecture:** Fix `marked` GFM `del` tokenizer in `src/markdown.ts` to match only double tildes `~~...~~`; upgrade Rust transcript sync (`antigravity_sync.rs` + `commands.rs`) to stream full logs on demand using deterministic `turn_id`s and cursor-based pages while keeping initial 25-turn load fast; wire frontend progressive scroll-up loading, scroll-anchor preservation, scroll-to-bottom FAB, hover `Copy`, and undo confirmation dialog across `src/state.ts`, `src/ui/chat.ts`, `src/main.ts`, and `src/styles/app.css`.

**Tech Stack:** TypeScript, Vitest + jsdom, Marked + DOMPurify, Tauri v2, Rust (tokio, serde_json, rusqlite).

## Global Constraints
- Must preserve snappy initial render and low DOM weight on Celeron N4020 ("chat nya ga panjang, tapi tiap scroll ke load").
- Preserve backward compatibility for mock `ApiClient` callers in tests that implement only `getConversationTranscript` (default `{ local_id, turns }`).
- User bubble `Copy` and `Undo` actions appear only on hover / `:focus-within` (`pas hover`).
- Undo confirmation uses a centered lightweight modal dialog (`dialog`), never immediate destructive rollback and never native blocking `window.confirm`.
- Reuse existing CSS variables (`--bg-pill`, `--border-card`, `--bg-backdrop`, `--bg-modal-body`, `--text-primary`, `--accent-red`, etc.) and clean helpers without duplicate logic.

## Review Focus
1. **Tail vs full-file `turn_id` stability:** Scrolling up across the 2 MiB boundary in `transcript.jsonl` must never rename `turn_id`s or duplicate turns in the merged timeline.
2. **Rollback on >2 MiB logs:** `undo_conversation_turn_cmd` -> `find_rollback_step_idx` and `trim_jsonl_file_from_step` must stream full `transcript.jsonl` instead of truncating to the last 2 MiB via `read_tail_window_string`.
3. **Live polling with scrolled-up history:** 1.5s `poll_antigravity_live_cmd` tail updates must merge cleanly without erasing older loaded turns or jumping the viewport when user is reading history.
4. **Hover `Copy` & `Undo` focus/keyboard access + Undo modal safety:** Clicking `Undo` alone must NOT invoke `undoConversationTurn` until user clicks `Undo Turn` in the dialog; `Cancel`, backdrop click, or `Escape` must abort cleanly.
5. **Markdown tilde handling:** Single `~1.268 ... ~2.443` and multi-line `(~1268)\n(~2286)` must never produce `<del>`, while `~~struck~~` still produces `<del>struck</del>`.

---

### Task 1: Restrict Markdown Strikethrough to Double Tildes (`~~...~~`)

**Files:**
- Modify: `src/markdown.ts`
- Test: `src/core.test.ts`

**Interfaces:**
- Produces: updated `renderSafeMarkdown(md: string): string` ignoring single-tilde pairs.

- [ ] **Step 1:** Read tail of `src/core.test.ts` to inspect existing `renderSafeMarkdown` tests.
- [ ] **Step 2:** Write failing tests in `src/core.test.ts` verifying single-tilde numbers/phrases (`~1.268 ... ~2.443`, multiline `(~1268 tok)\n(~2286 tok)`, `a ~foo~ b`) produce zero `<del>` while `~~coret~~` renders `<del>coret</del>`.
- [ ] **Step 3:** Run `npx vitest run src/core.test.ts` and watch the new test fail (RED).
- [ ] **Step 4:** Override `del` tokenizer via `markedInstance.use({ tokenizer: { del(src) { ... } } })` in `src/markdown.ts` using strict double-tilde regex `DOUBLE_TILDE_DEL_RE`.
- [ ] **Step 5:** Run `npx vitest run src/core.test.ts` (GREEN) and commit Task 1.

---

### Task 2: Backend Cursor-Paginated Transcript History & Streaming Rollback (`>2 MiB` / `>60` Turns)

**Files:**
- Modify: `src-tauri/src/models.rs`
- Modify: `src-tauri/src/antigravity_sync.rs`
- Modify: `src-tauri/src/commands.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes & Produces:
  - `Transcript` fields in `models.rs`: `local_id`, `turns`, `has_more_older: bool`, `total_turns: usize`, `oldest_loaded_index: usize` (with `#[serde(default)]`).
  - `load_brain_transcript_page_from_dirs(gemini_dirs: &[PathBuf], local_id: &str, agy_id: &str, limit: Option<usize>, before_turn_id: Option<&str>, before_created_at_ms: Option<u64>, allow_full_scan: bool) -> Option<Transcript>`
  - Keep `load_brain_transcript_from_dirs(gemini_dirs, local_id, agy_id) -> Option<Transcript>` returning tail/complete turns cleanly.
  - Tauri command `get_conversation_transcript_page(ctx, local_id, limit: Option<usize>, before_turn_id: Option<String>, before_created_at_ms: Option<u64>) -> Result<Transcript, String>` registered in `lib.rs`.
  - Streaming `trim_jsonl_file_from_step` & `find_rollback_step_idx` for files > 2 MiB.

- [ ] **Step 1:** Write failing Rust unit tests in `src-tauri/src/antigravity_sync.rs` & `src-tauri/src/commands.rs` (or `storage.rs`/sync tests) covering: (a) loading page 0 (25 turns) + scrolling back across >70 turns / >2.2 MiB file all the way to `"old early turn"` with deterministic `turn_id`s, and (b) `trim_jsonl_file_from_step` on a >2.2 MiB file preserving lines earlier than the 2 MiB tail.
- [ ] **Step 2:** Run `cargo test --manifest-path src-tauri/Cargo.toml` on those tests to confirm RED.
- [ ] **Step 3:** Implement `Transcript` pagination fields, deterministic `imported-step-{si}` turn IDs, streaming JSONL parsing + cache flag, cursor paging in `antigravity_sync.rs` and `commands.rs` (removing the hard `60`-turn `drain` limit), and `get_conversation_transcript_page` registration in `lib.rs`.
- [ ] **Step 4:** Run `cargo test --manifest-path src-tauri/Cargo.toml` and verify all Rust tests pass (GREEN).
- [ ] **Step 5:** Commit Task 2.

---

### Task 3: Frontend Lazy-Load Older Messages on Scroll-Up & Scroll-to-Bottom Button

**Files:**
- Modify: `src/types.ts`
- Modify: `src/ipc.ts`
- Modify: `src/state.ts`
- Modify: `src/ui/icons.ts`
- Modify: `src/ui/chat.ts`
- Modify: `src/main.ts`
- Modify: `src/styles/app.css`
- Test: `src/core.test.ts`, `src/ui.test.ts`

**Interfaces:**
- Produces:
  - `Transcript` optional pagination fields + `getConversationTranscriptPage?` in `ipc.ts`
  - State helpers in `src/state.ts`: `DEFAULT_CHAT_PAGE_SIZE = 25`, `mergeLatestTranscriptTail(prev, nextTail)`, `prependOlderTranscriptPage(prev, olderPage)`
  - `#chat-scroll-bottom-btn` (`data-action="scroll-chat-bottom"`) & `#chat-older-loader` (`data-action="load-older-turns"`) in `src/ui/chat.ts`

- [ ] **Step 1:** Write failing unit tests in `src/core.test.ts` (tail merge / prepend helpers) and `src/ui.test.ts` (initial 25-turn window rendering, scroll-up / click load older prepends earlier turns preserving scroll anchor & surviving live poll updates, and `#chat-scroll-bottom-btn` visibility toggling + click scrolling to bottom).
- [ ] **Step 2:** Run `npx vitest run` to confirm new tests fail (RED).
- [ ] **Step 3:** Implement `types.ts`, `ipc.ts`, `state.ts` helpers, `ICONS.arrowDown`, `chat.ts` paginated rendering + top older loader + scroll-to-bottom FAB, `main.ts` scroll-top fetch with `scrollHeight` anchor preservation + `syncScrollBottomBtn()` + tail-preserving poll merge, and `app.css`.
- [ ] **Step 4:** Run `npx vitest run` to verify GREEN.
- [ ] **Step 5:** Commit Task 3.

---

### Task 4: User Bubble Hover `Copy` Button & Undo Confirmation Dialog

**Files:**
- Modify: `src/state.ts`
- Modify: `src/ui/chat.ts`
- Modify: `src/main.ts`
- Modify: `src/styles/app.css`
- Modify: `src/ui.test.ts`

**Interfaces:**
- Produces:
  - `PendingUndoConfirm` in `src/state.ts`
  - `renderUndoConfirmModalHtml(pending: PendingUndoConfirm | null): string` in `src/ui/chat.ts`
  - Actions: `copy-turn` (on user bubble + assistant footer), `undo-turn` (opens dialog), `confirm-undo-turn`, `cancel-undo-turn`

- [ ] **Step 1:** Write failing UI tests in `src/ui.test.ts` checking: (a) `.rg-user-msg-row` renders both hover `Copy` and `Undo` buttons and `Copy` copies `turn.user_text` cleanly, (b) clicking `Undo` opens `#undo-confirm-modal-slot` dialog WITHOUT calling `undoConversationTurn` until `confirm-undo-turn` is clicked, and (c) `cancel-undo-turn` / backdrop / `Escape` closes dialog leaving turns untouched; update existing undo assertions in `ui.test.ts` to confirm the modal.
- [ ] **Step 2:** Run `npx vitest run src/ui.test.ts` to confirm RED.
- [ ] **Step 3:** Implement hover `.rg-user-msg-actions` (`Copy` + `Undo`), `PendingUndoConfirm` state & modal UI, `Escape`/backdrop handling, `hasAnyFloatingOverlayOpen` integration, and CSS styling.
- [ ] **Step 4:** Run full verification: `npx vitest run`, `npm run build`, and `cargo test --manifest-path src-tauri/Cargo.toml` (GREEN), plus review & local install check.
- [ ] **Step 5:** Commit Task 4.
