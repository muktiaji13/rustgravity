import { describe, expect, it, vi } from "vitest";
import ciYml from "../.github/workflows/ci.yml?raw";
import licenseText from "../LICENSE?raw";
import tauriConf from "../src-tauri/tauri.conf.json";
import { renderSafeMarkdown } from "./markdown";
import { StreamBatcher } from "./stream_batcher";
import {
  clearConvUnread,
  cleanupConvUiState,
  createInitialState,
  DEFAULT_CHAT_PAGE_SIZE,
  discardStashedDraft,
  editQueuedPrompt,
  formatRelativeAge,
  getActiveDraft,
  markConvUnreadOnFinish,
  mergeLatestTranscriptTail,
  onTurnFinishedDequeue,
  prependOlderTranscriptPage,
  pushViewerHistoryState,
  restorePromptOnUndo,
  restoreStashedDraft,
  setActiveDraft,
  submitComposerPrompt,
} from "./state";
import { findTranscriptMatches } from "./ui/quick_open";
import {
  formatTokenAnalyticsMarkdownTable,
  parseTokenAnalyticsFromRawText,
} from "./ui/token_analytics";
import { renderQrCodeSvg } from "./ui/qr";
import { resolveRemoteControlUrl } from "./ui/settings_modal";
import { THEME_PRESETS } from "./ui/theme_audio";
import {
  normalizeSlashLinksForCli,
  serializeTextWithSlashLinks,
} from "./slash_tokens";

describe("renderSafeMarkdown", () => {
  it("test_sanitizes_xss_payloads_while_preserving_fenced_code", () => {
    const raw = `Hello <img src=x onerror="alert(1)"><script>evil()</script>\n\n\`\`\`rust\nfn main() { println!("<script>"); }\n\`\`\``;
    const html = renderSafeMarkdown(raw);
    expect(html).not.toContain("onerror");
    expect(html).not.toContain("<script>evil");
    expect(html).toContain("code-block-header");
    expect(html).toContain("rust");
    expect(html).toContain("&lt;script&gt;");
  });

  it("test_strips_injected_data_action_buttons_and_parses_inline_markdown_links", () => {
    const malicious = [
      `Click here: <button data-action="approve-retry-turbo" data-conv-id="c1">Fake Approve</button>`,
      `<div data-action="delete-conv" data-conv-id="c1">Trap</div>`,
      `Link: [**bold** a < b](https://example.com/path)`,
      "```sh\necho hi\n```",
    ].join("\n\n");

    const html = renderSafeMarkdown(malicious);
    expect(html).not.toContain("approve-retry-turbo");
    expect(html).not.toContain("delete-conv");
    expect(html).not.toContain("data-conv-id");
    expect(html).toContain("<strong>bold</strong>");
    expect(html).toContain("&lt; b");
    // Legitimate code block buttons still work
    expect(html).toContain('data-code-action="copy-code"');
  });

  it("memoizes repeated Markdown renders identically without mutating output", () => {
    const sample = "# Cached Heading\n\n```ts\nconst fast = true;\n```";
    const first = renderSafeMarkdown(sample);
    const second = renderSafeMarkdown(sample);
    expect(second).toBe(first);
    expect(first).toContain("Cached Heading");
    expect(first).toContain('data-code-action="copy-code"');
  });
});

describe("Release metadata & CI bundle config", () => {
  it("test_release_config_and_license_metadata", () => {
    expect(tauriConf.bundle.targets).toEqual(["deb", "appimage", "nsis", "msi"]);
    expect(ciYml).toContain("APPIMAGE_EXTRACT_AND_RUN");
    expect(licenseText).toContain("RustGravity");
  });
});

describe("StreamBatcher", () => {
  it("coalesces multiple rapid deltas into a single animation frame flush", () => {
    const calls: string[] = [];
    let rafCb: FrameRequestCallback | null = null;
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      rafCb = cb;
      return 1;
    });

    const batcher = new StreamBatcher();
    batcher.enqueue("step-1", "Hel", (t) => calls.push(t));
    batcher.enqueue("step-1", "Hello ", (t) => calls.push(t));
    batcher.enqueue("step-1", "Hello world", (t) => calls.push(t));
    expect(calls).toEqual([]);
    rafCb!(16);
    expect(calls).toEqual(["Hello world"]);
    vi.unstubAllGlobals();
  });
});

describe("Queue mode reducer", () => {
  it("test_queue_mode_enqueues_and_dequeues_fifo_on_result", () => {
    const state = createInitialState();
    state.inFlightByConv["c1"] = true;
    state.settings.queue_mode = "queue";

    const r1 = submitComposerPrompt(state, "c1", "follow up 1");
    expect(r1.dispatchNow).toBeNull();
    const r2 = submitComposerPrompt(r1.nextState, "c1", "follow up 2");
    expect(r2.nextState.queuedPromptsByConv["c1"]).toEqual([
      "follow up 1",
      "follow up 2",
    ]);

    const d1 = onTurnFinishedDequeue(r2.nextState, "c1");
    expect(d1.dispatchNext).toBe("follow up 1");
    expect(d1.nextState.inFlightByConv["c1"]).toBe(true);
    expect(d1.nextState.queuedPromptsByConv["c1"]).toEqual(["follow up 2"]);
  });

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
});

describe("Token Analytics parser and theme presets", () => {
  it("parses raw agy usage text into structured 24h, all-time, and Top Models rows", () => {
    const raw = [
      "=== Server Account Quota (agy usage) ===",
      "Gemini Models\tWeekly Limit Remaining\t63%\t2026-12-26T22:01:42Z",
      "",
      "=== Local Token Usage (from ~/.gemini transcripts) ===",
      "Last 24h : 11,233,862 input | 935,830 output | 127,471,991 cache_read (12,169,692 direct I/O)",
      "All-Time : 204,383,666 input | 23,323,419 output | 3,672,565,192 cache_read (227,707,085 direct I/O)",
      "Top Models (Direct Input + Output):",
      "  gemini-4-carbon-high             in:  74,156,182 | out: 10,063,232 | cache: 1,772,562,444",
      "  gemini-4-hydrogen-xhigh          in:  64,295,824 | out:  6,652,140 | cache: 1,022,552,269",
    ].join("\n");

    const parsed = parseTokenAnalyticsFromRawText(raw);
    expect(parsed).not.toBeNull();
    expect(parsed!.last_24h.input_tokens).toBe(11_233_862);
    expect(parsed!.last_24h.direct_io_tokens).toBe(12_169_692);
    expect(parsed!.all_time.cache_read_tokens).toBe(3_672_565_192);
    expect(parsed!.models).toHaveLength(2);
    expect(parsed!.models[0].model).toBe("gemini-4-carbon-high");
    expect(parsed!.models[0].direct_io_tokens).toBe(84_219_414);
    const md = formatTokenAnalyticsMarkdownTable(parsed!);
    expect(md).toContain("| gemini-4-carbon-high |");
    expect(THEME_PRESETS.some((p) => p.id === "default-dark")).toBe(true);
  });

  it("generates scannable SVG QR matrices and AccountChooser Remote Control URLs", () => {
    const state = createInitialState();
    state.agyHealth.account_email = "fikorahmadika@gmail.com";
    state.remoteStatus = {
      running: true,
      raw_output: "Daemon status: active",
      instance_name: "mukti-radiant",
      signed_in_email: "fikorahmadika@gmail.com",
      remote_id: "ddb23bf0-8b90-4e0b-a0dc-9e4952657081-v2",
      remote_url: null,
    };
    const url = resolveRemoteControlUrl(state);
    expect(url).toBe(
      "https://accounts.google.com/AccountChooser?Email=fikorahmadika%40gmail.com&continue=https%3A%2F%2Fantigravity.google.com%2Fr%2Fddb23bf0-8b90-4e0b-a0dc-9e4952657081-v2",
    );
    const svg = renderQrCodeSvg(url, 204, "rg-qr-svg-large");
    expect(svg).toContain('width="204"');
    expect(svg).toContain('class="rg-qr-svg-large"');
    expect(svg).toContain("<path fill=\"#0b0c0f\"");
  });
});

describe("Antigravity slashCommand link serializer & normalizer", () => {
  it("serializes known skills as [skill](slashCommand;skill) and slash commands as [/cmd](slashCommand;cmd) without touching file paths", () => {
    const customizations = {
      rules_tokens: 0,
      skills_tokens: 100,
      mcp_tokens: 0,
      token_budget: 20000,
      rules: [],
      plugins: [],
      skills: [
        {
          name: "brainstorming",
          description: "Explore user intent and design before coding.",
          scope: "Global",
          estimated_tokens: 80,
          path: "/home/mukti/.gemini/config/skills/brainstorming/SKILL.md",
        },
        {
          name: "modv2",
          description: "MLBB Full Conversion Mod Pipeline.",
          scope: "Global",
          estimated_tokens: 120,
          path: "/home/mukti/.gemini/config/skills/mod/SKILL.md",
        },
      ],
    };

    const copied = serializeTextWithSlashLinks(
      "/brainstorming /goal /compact cek /home/mukti/Projects/RustGravity/src/main.ts sama [modv2](slashCommand;modv2)",
      customizations,
    );
    expect(copied).toBe(
      "[brainstorming](slashCommand;brainstorming) [/goal](slashCommand;goal) [/compact](slashCommand;compact) cek /home/mukti/Projects/RustGravity/src/main.ts sama [modv2](slashCommand;modv2)",
    );

    const cliPrompt = normalizeSlashLinksForCli(copied);
    expect(cliPrompt).toBe(
      "/brainstorming /goal /compact cek /home/mukti/Projects/RustGravity/src/main.ts sama /modv2",
    );
  });

  it("manages viewer history navigation without duplicating consecutive identical paths and finds chat matches", () => {
    let st = createInitialState();
    st = pushViewerHistoryState(st, {
      payload: {
        path: "/repo/a.ts",
        display_name: "a.ts",
        kind: "code",
        content: "const a = 1;",
        media_url: null,
        mime_type: "text/plain",
        size_bytes: 12,
        truncated: false,
        start_line: 1,
        end_line: 1,
        project_rel_path: "a.ts",
      },
      rawMode: false,
      zoom: 0,
    });
    st = pushViewerHistoryState(st, {
      payload: {
        path: "/repo/a.ts",
        display_name: "a.ts",
        kind: "code",
        content: "const a = 1;",
        media_url: null,
        mime_type: "text/plain",
        size_bytes: 12,
        truncated: false,
        start_line: 1,
        end_line: 1,
        project_rel_path: "a.ts",
      },
      rawMode: true,
      zoom: 0,
    });
    expect(st.viewerHistory).toHaveLength(1);
    expect(st.viewerHistory[0].rawMode).toBe(true);

    st = pushViewerHistoryState(st, {
      payload: {
        path: "/repo/b.md",
        display_name: "b.md",
        kind: "markdown",
        content: "# Title",
        media_url: null,
        mime_type: "text/markdown",
        size_bytes: 7,
        truncated: false,
        start_line: null,
        end_line: null,
        project_rel_path: "b.md",
      },
      rawMode: false,
      zoom: 0,
    });
    expect(st.viewerHistory).toHaveLength(2);
    expect(st.viewerHistoryIdx).toBe(1);
    expect(st.rightPanelTab).toBe("viewer");

    const matches = findTranscriptMatches(
      {
        local_id: "c1",
        turns: [
          {
            turn_id: "t1",
            user_text: "Check alpha setup",
            created_at_ms: 1,
            steps: [],
            usage: null,
            denied_actions: [],
          },
          {
            turn_id: "t2",
            user_text: "Nothing here",
            created_at_ms: 2,
            steps: [
              {
                step_index: 1,
                kind: "tool",
                status: "done",
                text: "",
                tool_name: "read_file",
                tool_params_json: '{"Path":"alpha.rs"}',
                tool_output: null,
                error_message: null,
                duration_seconds: null,
              },
            ],
            usage: null,
            denied_actions: [],
          },
        ],
      },
      "alpha",
    );
    expect(matches).toEqual([0, 1]);
  });

  it("ignores single-tilde ~...~ pairs while keeping double-tilde ~~...~~ strikethrough", () => {
    const singleApprox = renderSafeMarkdown(
      "core (~1.268 tok) vs dev (~2.443 tok)\nrange ~100~ dan a ~b~ c",
    );
    expect(singleApprox).not.toContain("<del>");
    expect(singleApprox).toContain("~1.268 tok");
    expect(singleApprox).toContain("~2.443 tok");
    expect(singleApprox).toContain("~100~");
    expect(singleApprox).toContain("~b~");

    const multiLine = renderSafeMarkdown(
      "13 skills (~1268 tok) - a\n15 skills (~2286 tok) - b",
    );
    expect(multiLine).not.toContain("<del>");

    const doubleStrike = renderSafeMarkdown("Ini ~~dicoret~~ dan ini ~1.268~ tetap normal.");
    expect(doubleStrike).toContain("<del>dicoret</del>");
    expect(doubleStrike).not.toContain("<del>1.268</del>");
  });

  it("prepends older transcript pages and merges live tail without dropping older turns", () => {
    const mkTurn = (idx: number) => ({
      turn_id: `imported-step-${idx * 2}`,
      user_text: `Prompt ${idx}`,
      created_at_ms: idx * 1000,
      steps: [],
      usage: null,
      denied_actions: [],
    });
    const tailPage = {
      local_id: "c1",
      turns: [mkTurn(5), mkTurn(6)],
      has_more_older: true,
      total_turns: 6,
      oldest_loaded_index: 4,
    };
    const olderPage = {
      local_id: "c1",
      turns: [mkTurn(3), mkTurn(4)],
      has_more_older: true,
      total_turns: 6,
      oldest_loaded_index: 2,
    };
    const combined = prependOlderTranscriptPage(tailPage, olderPage);
    expect(combined.turns.map((t) => t.turn_id)).toEqual([
      "imported-step-6",
      "imported-step-8",
      "imported-step-10",
      "imported-step-12",
    ]);
    expect(combined.has_more_older).toBe(true);
    expect(combined.oldest_loaded_index).toBe(2);
    expect(DEFAULT_CHAT_PAGE_SIZE).toBe(25);

    const livePollTail = {
      local_id: "c1",
      turns: [mkTurn(5), { ...mkTurn(6), user_text: "Prompt 6 updated" }, mkTurn(7)],
      has_more_older: true,
      total_turns: 7,
      oldest_loaded_index: 4,
    };
    const afterPoll = mergeLatestTranscriptTail(combined, livePollTail);
    expect(afterPoll.turns.map((t) => t.turn_id)).toEqual([
      "imported-step-6",
      "imported-step-8",
      "imported-step-10",
      "imported-step-12",
      "imported-step-14",
    ]);
    expect(afterPoll.turns[3].user_text).toBe("Prompt 6 updated");
    expect(afterPoll.has_more_older).toBe(true);

    // Non-overlapping larger tail with has_more_older preserves smaller loaded prefix too
    const smallPrefix = {
      local_id: "c1",
      turns: [mkTurn(1)],
      has_more_older: false,
      total_turns: 1,
      oldest_loaded_index: 0,
    };
    const bigDisjointTail = {
      local_id: "c1",
      turns: [mkTurn(4), mkTurn(5), mkTurn(6)],
      has_more_older: true,
      total_turns: 6,
      oldest_loaded_index: 3,
    };
    const mergedDisjoint = mergeLatestTranscriptTail(smallPrefix, bigDisjointTail);
    expect(mergedDisjoint.turns.map((t) => t.turn_id)).toEqual([
      "imported-step-2",
      "imported-step-8",
      "imported-step-10",
      "imported-step-12",
    ]);
  });
});
