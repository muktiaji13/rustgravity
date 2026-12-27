# Antigravity UX Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring RustGravity's conversation progress, sidebar status dots/spinners/ages, grouped tool timeline, separated editable composer queue, and Turn 1 undo reliability to near-1:1 Antigravity parity without hurting idle CPU on Celeron N4020.

**Architecture:** Extend `AppState` in `src/state.ts` with pure reducers for per-conversation drafts (`draftByConv`), LIFO draft stashing (`stashedDraftsByConv`), background unread markers (`unreadByConv`), and live turn timestamps (`turnStartedAtByConv`). Render Antigravity-style flat grouped tool rows and continuous elapsed progress in `src/ui/chat.ts`, icon-only sidebar states in `src/ui/sidebar.ts`, and a separated `.rg-queue-panel` above `.rg-composer-box` in `src/ui/composer.ts`, plus fix the 0-byte CLI transcript rollback fallback in `src-tauri/src/antigravity_sync.rs`.

**Tech Stack:** TypeScript, Vanilla DOM + CSS, Vitest + jsdom, Rust (Tauri v2 + rusqlite).

**Spec:** `docs/superpowers/specs/2026-12-27-antigravity-ux-parity-design.md`

## Global Constraints

- Target hardware is Intel Celeron N4020 (2C/2T, 7.6 GiB RAM): `0.0%` idle CPU (active 1s elapsed timer runs ONLY while at least one turn is in-flight; 30s sidebar relative-age tick updates `[data-age-ts]` `textContent` in-place without rebuilding DOM).
- All `cargo` and `npm run build` commands must run through `./scripts/env-hdd.sh` so build artifacts stay on `/mnt/hdd`.
- All rendered user text, tool args, filenames, and outputs must pass through `escapeHtml` / `renderSafeMarkdown`.
- Preserve existing DOM/action hooks (`data-step-key`, `data-step-status-key`, `data-action="inspect-step-task"`, `#live-turn-progress-bar`, `#live-turn-progress-label`, `.rg-permission-card`, `data-action="undo-turn"`, `data-action="remove-queued"`).

## Review Focus

- Clicking **Edit Queue** or **Undo** twice in a row while `#composer-input` already contains unsent text must stack both unsent drafts in `stashedDraftsByConv` without losing the first stash or concatenating prompts.
- Switching from Conversation A (with typed unsent text) to unread Conversation B and clicking **Undo** there must keep Conversation A's draft isolated in `draftByConv[convA]` instead of stashing it under `convB`.
- Calling `step_delta` on an active turn must update existing `[data-step-key]` output/status/labels in-place without collapsing an open `<details>` group or clearing user selection/scroll.
- Clicking **Stop** or **Undo** on an active turn while prompts are queued must leave `inFlightByConv[convId] === false` and must NOT auto-dispatch queued prompts.
- Undoing Turn 1 of a CLI-linked conversation that also has a pre-existing IDE `transcript.jsonl` must return 0 turns (not fall back to the IDE transcript when CLI `transcript.jsonl` becomes 0 bytes).

---

### Task 1: State Reducers, Extended Relative Ages & Per-Conversation Drafts

**Files:**
- Modify: `src/state.ts:35-316`
- Test: `src/core.test.ts:1-155`

**Interfaces:**
- Produces:
  - `AppState` fields: `unreadByConv: Record<string, boolean>`, `turnStartedAtByConv: Record<string, number>`, `draftByConv: Record<string, string>`, `pendingNewDraft: string`, `stashedDraftsByConv: Record<string, string[]>`
  - `getActiveDraft(state: AppState): string`
  - `setActiveDraft(state: AppState, text: string): AppState`
  - `editQueuedPrompt(state: AppState, convId: string, index: number, currentDraft: string): { nextState: AppState; nextDraft: string | null }`
  - `restorePromptOnUndo(state: AppState, convId: string, restoredPrompt: string, currentDraft: string): { nextState: AppState; nextDraft: string }`
  - `restoreStashedDraft(state: AppState, convId: string, currentDraft: string): { nextState: AppState; nextDraft: string }`
  - `discardStashedDraft(state: AppState, convId: string): AppState`
  - `markConvUnreadOnFinish(state: AppState, convId: string, isActiveConv: boolean): AppState`
  - `clearConvUnread(state: AppState, convId: string): AppState`
  - `cleanupConvUiState(state: AppState, convId: string): AppState`
  - `formatRelativeAge(timestampMs: number, nowMs?: number): string` supporting `now`, `m`, `h`, `d`, `w`, `mo`, `y`

- [ ] **Step 1: Write failing tests in `src/core.test.ts`**

Append tests to `src/core.test.ts` covering:
1. `formatRelativeAge` for `<60s` (`now`), `m`, `h`, `d`, `w`, `mo`, `y`.
2. `editQueuedPrompt` pulling full queued text, removing index, and pushing non-empty distinct `currentDraft` onto `stashedDraftsByConv[convId]` LIFO stack across two sequential edits.
3. `restorePromptOnUndo` clearing `inFlightByConv`/`turnStartedAtByConv`/`lastErrorByConv` and stacking non-empty distinct `currentDraft` without concatenation.
4. `restoreStashedDraft` swapping safely when `#composer-input` is non-empty, `discardStashedDraft` popping top, `draftByConv` / `pendingNewDraft` isolation, `markConvUnreadOnFinish` + `clearConvUnread`, and `cleanupConvUiState`.

```typescript
  it("formats relative ages across now, minutes, hours, days, weeks, months, and years", () => {
    const base = 1_800_000_000_000;
    expect(formatRelativeAge(base - 25_000, base)).toBe("now");
    expect(formatRelativeAge(base - 90_000, base)).toBe("1m");
    expect(formatRelativeAge(base - 4 * 3600_000, base)).toBe("4h");
    expect(formatRelativeAge(base - 6 * 86400_000, base)).toBe("6d");
    expect(formatRelativeAge(base - 14 * 86400_000, base)).toBe("2w");
    expect(formatRelativeAge(base - 65 * 86400_000, base)).toBe("2mo");
    expect(formatRelativeAge(base - 400 * 86400_000, base)).toBe("1y");
  });

  it("stacks stashed drafts on sequential queue edits and undo without concatenating, and tracks unread/drafts per conv", () => {
    let s = createInitialState();
    s = {
      ...s,
      activeConversationId: "c1",
      inFlightByConv: { c1: true, c2: true },
      turnStartedAtByConv: { c1: 1000, c2: 2000 },
      queuedPromptsByConv: { c1: ["queued one", "queued two"] },
    };
    s = setActiveDraft(s, "unsent draft A");
    expect(getActiveDraft(s)).toBe("unsent draft A");

    const edit1 = editQueuedPrompt(s, "c1", 0, getActiveDraft(s));
    expect(edit1.nextDraft).toBe("queued one");
    expect(edit1.nextState.queuedPromptsByConv["c1"]).toEqual(["queued two"]);
    expect(edit1.nextState.stashedDraftsByConv["c1"]).toEqual(["unsent draft A"]);

    const edit2 = editQueuedPrompt(edit1.nextState, "c1", 0, edit1.nextDraft!);
    expect(edit2.nextDraft).toBe("queued two");
    expect(edit2.nextState.queuedPromptsByConv["c1"]).toEqual([]);
    expect(edit2.nextState.stashedDraftsByConv["c1"]).toEqual([
      "unsent draft A",
      "queued one",
    ]);

    const undone = restorePromptOnUndo(edit2.nextState, "c1", "sent turn 1", edit2.nextDraft!);
    expect(undone.nextDraft).toBe("sent turn 1");
    expect(undone.nextState.inFlightByConv["c1"]).toBe(false);
    expect(undone.nextState.turnStartedAtByConv["c1"]).toBeUndefined();
    expect(undone.nextState.stashedDraftsByConv["c1"]).toEqual([
      "unsent draft A",
      "queued one",
      "queued two",
    ]);

    const swapped = restoreStashedDraft(undone.nextState, "c1", undone.nextDraft);
    expect(swapped.nextDraft).toBe("queued two");
    expect(swapped.nextState.stashedDraftsByConv["c1"]).toEqual([
      "unsent draft A",
      "queued one",
      "sent turn 1",
    ]);

    const discarded = discardStashedDraft(swapped.nextState, "c1");
    expect(discarded.stashedDraftsByConv["c1"]).toEqual([
      "unsent draft A",
      "queued one",
    ]);

    let bg = markConvUnreadOnFinish(discarded, "c2", false);
    expect(bg.unreadByConv["c2"]).toBe(true);
    bg = markConvUnreadOnFinish(bg, "c1", true);
    expect(bg.unreadByConv["c1"]).toBeUndefined();
    bg = clearConvUnread(bg, "c2");
    expect(bg.unreadByConv["c2"]).toBeUndefined();

    const cleaned = cleanupConvUiState(bg, "c1");
    expect(cleaned.stashedDraftsByConv["c1"]).toBeUndefined();
    expect(cleaned.draftByConv["c1"]).toBeUndefined();
  });
```

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/core.test.ts`
Expected: FAIL (`editQueuedPrompt`, `restorePromptOnUndo`, etc. not exported from `./state`).

- [ ] **Step 3: Implement state extensions, helpers, and `formatRelativeAge` in `src/state.ts`**

Add `unreadByConv`, `turnStartedAtByConv`, `draftByConv`, `pendingNewDraft`, and `stashedDraftsByConv` to `AppState` and `createInitialState()`, implement all pure helpers listed in Interfaces (ensuring `submitComposerPrompt` and `onTurnFinishedDequeue` set/clear `turnStartedAtByConv` cleanly when dispatching), and extend `formatRelativeAge` with `w`, `mo`, `y`.

- [ ] **Step 4: Run Vitest to verify GREEN**

Run: `npx vitest run src/core.test.ts`
Expected: PASS (all tests in `src/core.test.ts` pass).

- [ ] **Step 5: Commit Task 1**

```bash
git add src/state.ts src/core.test.ts
git commit -m "feat(state): add per-conv drafts, stash stack, unread tracking, and full relative age units"
```

---

### Task 2: Sidebar Running Loader Icon, Blue Unread Dot & Live Relative Age

**Files:**
- Modify: `src/ui/icons.ts:142-151`
- Modify: `src/ui/sidebar.ts:6-135`
- Modify: `src/main.ts:298-325,796-827,1059-1304,3344-3366`
- Modify: `src/styles/app.css:347-400`
- Test: `src/ui.test.ts`

**Interfaces:**
- Consumes: `unreadByConv`, `clearConvUnread`, `markConvUnreadOnFinish`, `formatRelativeAge` from `src/state.ts`.
- Produces:
  - `ICONS.convRunning` SVG in `src/ui/icons.ts`
  - `.rg-conv-running`, `.rg-conv-unread-dot`, `.rg-conv-age[data-age-ts]` in `src/ui/sidebar.ts`

- [ ] **Step 1: Write failing UI tests in `src/ui.test.ts`**

Add test verifying:
1. Running conversation renders icon-only `.rg-conv-running` (no `"Running"` word clutter, no `.rg-conv-age`).
2. Background conversation (`conv-2`) finishing with `turn_finished` while `conv-1` is active transitions from `.rg-conv-running` to `.rg-conv-unread-dot` (blue dot, no `.rg-conv-age`).
3. Clicking `conv-2` clears `.rg-conv-unread-dot` and displays `.rg-conv-age[data-age-ts]` (`"now"`), and advancing fake timers or calling age tick updates `"now"` -> `"1m"` when `updated_at_ms` ages past 60s.

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/ui.test.ts`
Expected: FAIL (existing `sidebar.ts` renders `<span>Running</span>` and lacks `.rg-conv-unread-dot` / `[data-age-ts]`).

- [ ] **Step 3: Implement sidebar icon-only spinner, blue unread dot, and 30s in-place age tick**

1. In `src/ui/icons.ts`, add `convRunning` (clean 4-node radial Antigravity-style SVG icon with `class="rg-icon rg-conv-running-icon"`).
2. In `src/ui/sidebar.ts`, update `renderConversationRow(conv, activeId, projectBadge, isRunning, isUnread)` so status precedence is `isRunning` -> `.rg-conv-running`, else `isUnread` -> `.rg-conv-unread-dot`, else `.rg-conv-age[data-age-ts="${conv.updated_at_ms}"]`.
3. In `src/styles/app.css`, style `.rg-conv-running-icon` spin animation (only exists when `.rg-conv-running` is mounted) and `.rg-conv-unread-dot` (`width: 7px; height: 7px; border-radius: 50%; background: var(--accent-blue);`).
4. In `src/main.ts`, update `selectConversation` (`clearConvUnread`), `turn_started` (`clearConvUnread`), `turn_finished` (`markConvUnreadOnFinish` when `convId !== state.activeConversationId && ev.status !== "INTERRUPTED"`), and add a 30s `setInterval` (cleared in unmount return fn) updating only `.rg-conv-age[data-age-ts]` `textContent` when `document.visibilityState !== "hidden"`.

- [ ] **Step 4: Run Vitest to verify GREEN**

Run: `npx vitest run src/ui.test.ts`
Expected: PASS (all tests in `src/ui.test.ts` pass; update line 1213 assertion in `src/ui.test.ts` from `toContain("Running")` to `.rg-conv-running .rg-conv-running-icon` if needed).

- [ ] **Step 5: Commit Task 2**

```bash
git add src/ui/icons.ts src/ui/sidebar.ts src/main.ts src/styles/app.css src/ui.test.ts
git commit -m "feat(sidebar): add icon-only running spinner, blue unread dot, and live relative ages"
```

---

### Task 3: Antigravity-Style Grouped Activity Timeline & Continuous Elapsed Progress

**Files:**
- Modify: `src/ui/chat.ts:19-215`
- Modify: `src/main.ts:1029-1215,3344-3366`
- Modify: `src/styles/app.css:523-605,2279-2295`
- Test: `src/ui.test.ts`

**Interfaces:**
- Consumes: `turnStartedAtByConv` from `src/state.ts`; `ICONS` from `src/ui/icons.ts`.
- Produces:
  - `formatElapsedDuration(ms: number): string`
  - `formatToolActivity(step: StepRecord): { verb: string; target: string; extBadge: string | null; fullTitle: string; lineRange: string | null }`
  - `summarizeActivityGroup(steps: StepRecord[]): string`
  - `.rg-activity-group` + `.rg-step-row` flat grouped DOM structure with `#live-turn-progress-bar`, `#live-turn-progress-label`, and `#live-turn-elapsed`, plus `.rg-user-msg-row` hover `Undo` trigger.

- [ ] **Step 1: Write failing UI tests in `src/ui.test.ts`**

Add tests verifying:
1. Contiguous tool and thinking steps group under `.rg-activity-group` (no `.rg-step-card` boxes), formatting `read_file` as `Analyzed` + extension badge + basename + `#L...`, `run_command` with `toolSummary` as `Ran <summary>`, `edit_file` as `Edited`, and `write_file` as `Created`.
2. While turn is running, `#live-turn-progress-bar` and `#live-turn-elapsed` tick continuously across `active` -> `done` transitions (using fake timers `vi.advanceTimersByTime(3000)` -> `"3s"`), and stop ticking when `turn_finished` fires.
3. Active turn hides `Copy` and final token metadata, exposes `Undo` right on `.rg-user-msg-row` as well as `.rg-turn-footer`, and preserves `[data-step-key]` live output updates (`README.md`).

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/ui.test.ts`
Expected: FAIL (`.rg-activity-group` and `.rg-step-row` not rendered; `#live-turn-elapsed` missing).

- [ ] **Step 3: Implement grouped Antigravity activity timeline, semantic formatters, and shared 1s in-flight timer**

1. In `src/ui/chat.ts`:
   - Implement `formatElapsedDuration`, `formatToolActivity`, `summarizeActivityGroup`, and contiguous non-response step grouping inside `renderTurn`.
   - Render `.rg-activity-group` `<details>` (open while `isTurnRunning || verbose`) with header `Worked for ...` / `[spinner] Working for ...` and phase label `Explored files, ran commands` etc.
   - Render each step as `.rg-step-row` `<details>` (`[data-step-key="${domKey}"]` on `.rg-step-body`, `[data-step-status-key="${domKey}"]` on the indicator, `data-action="inspect-step-task"` inside expandable details or action slot) — flat borderless row matching screenshot.
   - Render `#live-turn-progress-bar` with `#live-turn-progress-label` and `#live-turn-elapsed` whenever `isTurnRunning`.
   - Wrap `.rg-user-msg` in `.rg-user-msg-row` with a subtle `Undo` button (`data-action="undo-turn"`) on the sent prompt bubble in addition to `.rg-turn-footer`.
2. In `src/main.ts`:
   - Set/clear `turnStartedAtByConv[convId]` on `submitComposerPrompt`, `turn_started`, `approve-retry-*`, `turn_finished`, `undo-turn`.
   - Maintain a single 1s `syncLiveElapsedTimer()` interval that runs ONLY while `Object.values(state.inFlightByConv).some(Boolean)` and updates `#live-turn-elapsed` + `#live-turn-group-elapsed` `textContent` directly (zero `innerHTML` rebuild, 0% CPU when idle).
   - Update `<summary>` duration/text when existing tool/thinking nodes update in-place via `step_delta`.
3. In `src/styles/app.css`:
   - Style `.rg-activity-group`, `.rg-activity-phase`, `.rg-step-row`, `.rg-ext-badge`, `.rg-user-msg-row`, and `.rg-live-turn-bar`.

- [ ] **Step 4: Run Vitest to verify GREEN**

Run: `npx vitest run src/ui.test.ts`
Expected: PASS (all tests in `src/ui.test.ts` pass).

- [ ] **Step 5: Commit Task 3**

```bash
git add src/ui/chat.ts src/main.ts src/styles/app.css src/ui.test.ts
git commit -m "feat(chat): render Antigravity grouped activity rows and continuous elapsed progress"
```

---

### Task 4: Separated Queue Panel, Edit/Trash Actions, Per-Conv Drafts & Draft Stash Bar

**Files:**
- Modify: `src/ui/composer.ts:553-715`
- Modify: `src/main.ts:71,143-297,845-1028,1642-1670,1800-1807,2000-2061,2869-2886`
- Modify: `src/styles/app.css:756-816`
- Test: `src/ui.test.ts`

**Interfaces:**
- Consumes: `getActiveDraft`, `setActiveDraft`, `editQueuedPrompt`, `restorePromptOnUndo`, `restoreStashedDraft`, `discardStashedDraft`, `cleanupConvUiState` from `src/state.ts`.
- Produces:
  - Separated `.rg-queue-panel` above `.rg-composer-box` with `[data-action="edit-queued"]` (`ICONS.edit`) and `[data-action="remove-queued"]` (`ICONS.trash`).
  - `.rg-draft-stash-bar` with `[data-action="restore-stashed-draft"]` and `[data-action="dismiss-stashed-draft"]`.

- [ ] **Step 1: Write failing UI tests in `src/ui.test.ts`**

Add tests verifying:
1. Queued messages render inside `.rg-queue-panel` **outside and above** `.rg-composer-box` (i.e. `composerBox.contains(queuePanel) === false`, `queuePanel.compareDocumentPosition(composerBox) & Node.DOCUMENT_POSITION_FOLLOWING`), with Edit (`[data-action="edit-queued"]`) and Trash (`[data-action="remove-queued"]`) buttons on the right of each row.
2. Clicking Edit moves the FULL queued text into `#composer-input`, removes that item from the queue, and if `#composer-input` already had unsent text, saves it in `.rg-draft-stash-bar` without concatenating; clicking `Restore` swaps cleanly, clicking `Discard` drops the top stash, and clicking Trash deletes the queued item.
3. Typing in `conv-1`, switching to `conv-2`, and clicking `Undo` on `conv-2` keeps `conv-1`'s draft intact when switching back.

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/ui.test.ts`
Expected: FAIL (`.rg-queue-panel` does not exist; queue is still inside `.rg-composer-box`; `edit-queued` not handled).

- [ ] **Step 3: Implement separated `.rg-queue-panel`, `.rg-draft-stash-bar`, and per-conv draft wiring**

1. In `src/ui/composer.ts`:
   - Render `.rg-queue-panel` OUTSIDE and ABOVE `.rg-composer-box` inside `.rg-composer-wrap`, showing `#N` + full wrapped/clamped prompt text on the left and Edit (`ICONS.edit`) + Trash (`ICONS.trash`) buttons on the right.
   - Render `.rg-draft-stash-bar` inside `.rg-composer-box` above `#composer-input` when `stashedDraftsByConv[convId]?.length > 0`.
2. In `src/main.ts`:
   - Remove `let draftText = ""` and read/write via `getActiveDraft(state)` / `setActiveDraft(state, ...)`.
   - Carry `pendingNewDraft` when `createConversationForProject` runs from `activeConversationId === null`.
   - Wire `edit-queued`, `restore-stashed-draft`, `dismiss-stashed-draft`, update `undo-turn` to use `restorePromptOnUndo`, and call `cleanupConvUiState` on `delete-conv` / `conv-menu-delete`.
3. In `src/styles/app.css`:
   - Style `.rg-queue-panel`, `.rg-queue-header`, `.rg-queue-item`, `.rg-queue-item-actions`, `.rg-draft-stash-bar`, and boost `.rg-popover` `z-index: 40`.

- [ ] **Step 4: Run Vitest to verify GREEN**

Run: `npx vitest run`
Expected: PASS (both `src/core.test.ts` and `src/ui.test.ts` pass completely).

- [ ] **Step 5: Commit Task 4**

```bash
git add src/ui/composer.ts src/main.ts src/styles/app.css src/ui.test.ts
git commit -m "feat(composer): separate queue panel above input with edit/trash and draft stash isolation"
```

---

### Task 5: Fix 0-Byte CLI Transcript Fallback After Turn 1 Undo

**Files:**
- Modify: `src-tauri/src/antigravity_sync.rs:507-560`
- Test: `src-tauri/src/antigravity_sync.rs:2460-2529`

**Interfaces:**
- Modifies: `load_brain_transcript_from_dirs(gemini_dirs: &[PathBuf], local_id: &str, agy_id: &str) -> Option<Transcript>`

- [ ] **Step 1: Write failing Rust unit test in `src-tauri/src/antigravity_sync.rs`**

Add `test_load_brain_transcript_does_not_fallback_to_ide_after_turn_one_undo_zeros_cli_transcript` creating:
- `antigravity/brain/conv-undo-t1/.../transcript.jsonl` with Turn 1 (older mtime).
- `antigravity-cli/conversations/conv-undo-t1.db` (`steps` empty after Turn 1 rollback) and `antigravity-cli/brain/conv-undo-t1/.../transcript.jsonl` (0 bytes, newer mtime).
Assert `load_brain_transcript_from_dirs` returns `Some(Transcript)` with `turns.is_empty() == true`.

- [ ] **Step 2: Run Cargo test to confirm RED**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml test_load_brain_transcript_does_not_fallback_to_ide_after_turn_one_undo_zeros_cli_transcript`
Expected: FAIL (currently falls back to `antigravity` IDE transcript and returns 1 turn).

- [ ] **Step 3: Fix `load_brain_transcript_from_dirs` in `src-tauri/src/antigravity_sync.rs`**

Allow `antigravity-cli/.../transcript.jsonl` files with `meta.len() == 0` to compete in `best_choice` by `mtime_ms` (and if `best_sub == "antigravity-cli"` with `len == 0` or `db_max_step == Some(None)`, return `Some(Transcript { local_id: local_id.to_string(), turns: Vec::new() })` immediately without falling back to IDE).

- [ ] **Step 4: Run full Rust test suite & TypeScript build/test suite**

Run: `./scripts/env-hdd.sh cargo test --manifest-path src-tauri/Cargo.toml && ./scripts/env-hdd.sh npm run build && npx vitest run`
Expected: PASS (all Rust tests, `tsc --noEmit && vite build`, and all Vitest tests pass).

- [ ] **Step 5: Commit Task 5**

```bash
git add src-tauri/src/antigravity_sync.rs
git commit -m "fix(sync): prevent 0-byte CLI transcript from falling back to IDE snapshot after Turn 1 undo"
```
