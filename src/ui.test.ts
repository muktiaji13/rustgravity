import { describe, expect, it, vi } from "vitest";
import type { ApiClient } from "./ipc";
import { mountApp } from "./main";
import type { BootstrapState, FrontendStreamEvent } from "./types";

function createMockClient() {
  let streamHandler: ((ev: FrontendStreamEvent) => void) | null = null;
  const now = Date.now();
  const bootstrap: BootstrapState = {
    settings: {
      agy_path: "/home/mukti/.gemini/bin/agy",
      data_dir: "/mnt/hdd/home/mukti/.local/share/rustgravity",
      default_model: "gemini-4-carbon-high",
      default_effort: "high",
      default_mode: "request-review",
      sandbox_enabled: false,
      remote_control_on_session: false,
      interface_layout: "software-engineering",
      queue_mode: "queue",
      send_key: "enter",
    },
    projects: [
      {
        id: "proj-1",
        name: "MuktOS",
        path: "/home/mukti/Projects/MuktOS",
        created_at_ms: now - 3600_000,
      },
    ],
    conversations: [
      {
        local_id: "conv-1",
        agy_conversation_id: "agy-conv-1",
        project_id: "proj-1",
        title: "Custom Linux OS Brainstorming",
        pinned: true,
        created_at_ms: now - 1800_000,
        updated_at_ms: now - 600_000,
        model: "gemini-4-carbon-high",
        effort: "high",
        mode: "request-review",
        last_usage: null,
      },
    ],
    models: [
      {
        id: "gemini-4-carbon-high",
        display_name: "Gemini 4 Carbon (High)",
        family_label: "Gemini 4 Carbon",
        effort: "high",
      },
      {
        id: "gemini-4-hydrogen-xhigh",
        display_name: "Gemini 4 Hydrogen (XHigh)",
        family_label: "Gemini 4 Hydrogen",
        effort: "xhigh",
      },
    ],
    agy_health: {
      found: true,
      binary_path: "/home/mukti/.gemini/bin/agy",
      version: "1.5.22",
      install_hint: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
    },
  };

  const client: ApiClient = {
    getBootstrapState: vi.fn().mockResolvedValue(bootstrap),
    saveAppSettings: vi.fn().mockImplementation(async (s) => s),
    addProjectFolder: vi.fn(),
    pickProjectFolderDialog: vi.fn().mockResolvedValue(null),
    pickContextFileDialog: vi.fn().mockResolvedValue(null),
    openExternalUrl: vi.fn().mockResolvedValue(undefined),
    removeProjectFolder: vi.fn().mockResolvedValue(undefined),
    createNewConversation: vi.fn(),
    renameConversation: vi.fn(),
    togglePinConversation: vi.fn(),
    updateConversationConfig: vi.fn().mockImplementation(async (id, model, effort, mode) => ({
      ...bootstrap.conversations[0],
      local_id: id,
      model,
      effort,
      mode,
    })),
    deleteConversation: vi.fn().mockResolvedValue(undefined),
    getConversationTranscript: vi.fn().mockResolvedValue({
      local_id: "conv-1",
      turns: [],
    }),
    sendChatMessage: vi.fn().mockResolvedValue("turn-1"),
    stopChatGeneration: vi.fn().mockResolvedValue(undefined),
    retryTurnWithMode: vi.fn().mockResolvedValue("turn-2"),
    listProjectFiles: vi.fn().mockResolvedValue(["README.md", "src/main.rs"]),
    getProjectGitDiff: vi.fn().mockResolvedValue({
      files: [{ status: "M", path: "README.md" }],
      diff_text: "+Hello MuktOS",
      is_git_repo: true,
    }),
    refreshModels: vi.fn().mockResolvedValue(bootstrap.models),
    remoteControl: vi.fn().mockResolvedValue({
      running: false,
      raw_output: "Daemon inactive",
    }),
    getUsage: vi.fn().mockResolvedValue("Quota: OK"),
    conversationsMaintenance: vi.fn().mockResolvedValue("0 conversations cleaned"),
    onStreamEvent: vi.fn().mockImplementation(async (cb) => {
      streamHandler = cb;
      return () => {
        streamHandler = null;
      };
    }),
  };

  return {
    client,
    emit(ev: FrontendStreamEvent) {
      streamHandler?.(ev);
    },
  };
}

describe("RustGravity Antigravity 2.0 UI", () => {
  it("renders sidebar sections, composer controls, and Settings modal matching reference screenshots", async () => {
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client } = createMockClient();

    await mountApp(root, client);

    expect(root.textContent).toContain("New Conversation");
    expect(root.textContent).toContain("Pinned Conversations");
    expect(root.textContent).toContain("Projects");
    expect(root.textContent).toContain("MuktOS");
    expect(root.textContent).toContain("Custom Linux OS Brainstorming");
    expect(root.textContent).toContain("Gemini 4 Carbon");

    const settingsBtn = root.querySelector<HTMLButtonElement>("[data-action='open-settings']");
    expect(settingsBtn).not.toBeNull();
    settingsBtn!.click();

    expect(root.textContent).toContain("General");
    expect(root.textContent).toContain("Interface Layout");
    expect(root.textContent).toContain("Knowledge Work");
    expect(root.textContent).toContain("Software Engineering");
    expect(root.textContent).toContain("Queue");
    expect(root.textContent).toContain("Ctrl+Enter");

    const aboutTab = root.querySelector<HTMLButtonElement>("[data-settings-tab='about']");
    expect(aboutTab).not.toBeNull();
    aboutTab!.click();
    expect(root.textContent).toContain("Unofficial Desktop UI for Google Antigravity CLI");
  });

  it("streams StepDelta updates and wires inline Permission Review retry action", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client, emit } = createMockClient();

    await mountApp(root, client);

    const textarea = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
    textarea.value = "Run ls -la";
    textarea.dispatchEvent(new Event("input"));

    const sendBtn = root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!;
    sendBtn.click();
    await Promise.resolve();
    await Promise.resolve();

    expect(client.sendChatMessage).toHaveBeenCalledWith("conv-1", "Run ls -la");

    emit({
      type: "turn_started",
      local_id: "conv-1",
      turn_id: "turn-1",
      pid: 4242,
    });
    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "turn-1",
      step: {
        step_index: 1,
        kind: "agent-response",
        status: "done",
        text: "Checking directory contents...",
        tool_name: null,
        tool_params_json: null,
        error_message: null,
        duration_seconds: 0.4,
      },
      delta: "Checking directory contents...",
    });
    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "turn-1",
      step: {
        step_index: 2,
        kind: "permission-denied",
        status: "error",
        text: "",
        tool_name: "run_command",
        tool_params_json: `{"CommandLine":"ls -la"}`,
        error_message: "permission check failed for unsandboxed ls -la",
        duration_seconds: 0.05,
      },
      delta: null,
    });
    emit({
      type: "turn_finished",
      local_id: "conv-1",
      turn_id: "turn-1",
      status: "SUCCESS",
      usage: null,
      denied_actions: ["Bash"],
      error: null,
    });

    expect(root.textContent).toContain("Checking directory contents...");
    const approveTurboBtn = root.querySelector<HTMLButtonElement>(
      "[data-action='approve-retry-turbo']",
    );
    expect(approveTurboBtn).not.toBeNull();
    approveTurboBtn!.click();
    await Promise.resolve();

    expect(client.retryTurnWithMode).toHaveBeenCalledWith("conv-1", "turbo");
    vi.unstubAllGlobals();
  });
});
