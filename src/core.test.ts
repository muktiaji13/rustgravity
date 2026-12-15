import { describe, expect, it, vi } from "vitest";
import { renderSafeMarkdown } from "./markdown";
import { StreamBatcher } from "./stream_batcher";
import {
  createInitialState,
  onTurnFinishedDequeue,
  submitComposerPrompt,
} from "./state";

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
});
