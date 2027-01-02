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
        id: "gemini-4-carbon-low",
        display_name: "Gemini 4 Carbon (Low)",
        family_label: "Gemini 4 Carbon",
        effort: "low",
      },
      {
        id: "gemini-4-carbon-medium",
        display_name: "Gemini 4 Carbon (Medium)",
        family_label: "Gemini 4 Carbon",
        effort: "medium",
      },
      {
        id: "gemini-4-carbon-high",
        display_name: "Gemini 4 Carbon (High)",
        family_label: "Gemini 4 Carbon",
        effort: "high",
      },
      {
        id: "gemini-4-hydrogen-medium",
        display_name: "Gemini 4 Hydrogen (Medium)",
        family_label: "Gemini 4 Hydrogen",
        effort: "medium",
      },
      {
        id: "gemini-4-hydrogen-xhigh",
        display_name: "Gemini 4 Hydrogen (XHigh)",
        family_label: "Gemini 4 Hydrogen",
        effort: "xhigh",
      },
      {
        id: "gemini-pro-orchestrator-neon",
        display_name: "Orchestrator (Neon)",
        family_label: "Orchestrator (Neon)",
        effort: null,
      },
      {
        id: "gemini-pro-orchestrator",
        display_name: "Orchestrator (Carbon)",
        family_label: "Orchestrator (Carbon)",
        effort: null,
      },
    ],
    agy_health: {
      found: true,
      binary_path: "/home/mukti/.gemini/bin/agy",
      version: "1.5.22",
      install_hint: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
    },
    cached_usage: {
      fetched_at_ms: now,
      description: "Rolling limits",
      raw_text: "",
      groups: [
        {
          name: "Gemini Models",
          description: "Gemini group",
          buckets: [
            {
              id: "gemini-weekly",
              name: "Weekly Limit Remaining",
              description: "Refreshes in 4 days, 5 hours.",
              window: "weekly",
              remaining_fraction: 0.63,
              reset_time: new Date(now + 4 * 24 * 3600_000 + 5 * 3600_000).toISOString(),
              disabled: false,
            },
            {
              id: "gemini-5h",
              name: "Five Hour Limit Remaining",
              description: "Refreshes in 2 hours.",
              window: "5h",
              remaining_fraction: 0.9,
              reset_time: new Date(now + 2 * 3600_000).toISOString(),
              disabled: false,
            },
          ],
        },
        {
          name: "Claude and GPT models",
          description: "3P group",
          buckets: [
            {
              id: "3p-weekly",
              name: "Weekly Limit Remaining",
              description: "Weekly limit reached.",
              window: "weekly",
              remaining_fraction: 0,
              reset_time: new Date(now + 18 * 3600_000).toISOString(),
              disabled: false,
            },
          ],
        },
      ],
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

  it("test_raw_html_anchor_click_intercepted_via_openExternalUrl", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client, emit } = createMockClient();
    await mountApp(root, client);

    emit({
      type: "turn_started",
      local_id: "conv-1",
      turn_id: "t-link",
      pid: 99,
    });
    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "t-link",
      step: {
        step_index: 1,
        kind: "agent-response",
        status: "done",
        text: `Raw HTML link: <a href="https://antigravity.google/docs">Docs</a>`,
        tool_name: null,
        tool_params_json: null,
        tool_output: null,
        error_message: null,
        duration_seconds: 0.1,
      },
      delta: null,
    });

    const link = root.querySelector<HTMLAnchorElement>(".rg-markdown a")!;
    expect(link).not.toBeNull();
    const clickEv = new MouseEvent("click", { bubbles: true, cancelable: true });
    link.dispatchEvent(clickEv);
    await Promise.resolve();

    expect(clickEv.defaultPrevented).toBe(true);
    expect(client.openExternalUrl).toHaveBeenCalledWith(
      "https://antigravity.google/docs",
    );
    vi.unstubAllGlobals();
  });

  it("test_stop_does_not_dispatch_queued_prompts_and_preserves_composer_focus", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client, emit } = createMockClient();
    await mountApp(root, client);

    // Start Turn 1
    let textarea = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
    textarea.value = "First prompt";
    root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!.click();
    await Promise.resolve();
    await Promise.resolve();

    emit({
      type: "turn_started",
      local_id: "conv-1",
      turn_id: "turn-1",
      pid: 101,
    });

    // User starts typing a follow-up while streaming steps arrive
    textarea = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
    textarea.focus();
    textarea.value = "Queued follow-up";
    textarea.setSelectionRange(6, 6);
    textarea.dispatchEvent(new Event("input", { bubbles: true }));

    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "turn-1",
      step: {
        step_index: 1,
        kind: "tool",
        status: "active",
        text: "",
        tool_name: "list_dir",
        tool_params_json: "{}",
        tool_output: "README.md",
        error_message: null,
        duration_seconds: null,
      },
      delta: null,
    });

    // Focus, draft value, and tool output rendering must all survive!
    const liveTextarea = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
    expect(document.activeElement).toBe(liveTextarea);
    expect(liveTextarea.value).toBe("Queued follow-up");
    expect(root.textContent).toContain("README.md");

    // Enqueue the follow-up prompt
    root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!.click();
    await Promise.resolve();
    expect(root.textContent).toContain("Queued #1");

    // Now click Stop (draft is empty and turn is busy)
    root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!.click();
    await Promise.resolve();
    expect(client.stopChatGeneration).toHaveBeenCalledWith("conv-1");

    // Backend emits TurnFinished INTERRUPTED; queued prompt MUST NOT auto-dispatch!
    vi.mocked(client.sendChatMessage).mockClear();
    emit({
      type: "turn_finished",
      local_id: "conv-1",
      turn_id: "turn-1",
      status: "INTERRUPTED",
      usage: null,
      denied_actions: [],
      error: "Generation stopped by user.",
    });
    await Promise.resolve();
    expect(client.sendChatMessage).not.toHaveBeenCalled();
    vi.unstubAllGlobals();
  });

  it("test_keep_denied_dismisses_card_and_composer_dropdown_keeps_global_defaults_and_null_project_breadcrumb", async () => {
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client, emit } = createMockClient();
    await mountApp(root, client);

    // Changing per-conversation mode to turbo must NOT clobber global saveAppSettings
    vi.mocked(client.saveAppSettings).mockClear();
    const modeSel = root.querySelector<HTMLSelectElement>("#composer-mode-select")!;
    modeSel.value = "turbo";
    modeSel.dispatchEvent(new Event("change", { bubbles: true }));
    await Promise.resolve();
    expect(client.updateConversationConfig).toHaveBeenCalled();
    expect(client.saveAppSettings).not.toHaveBeenCalled();

    // Trigger a denied turn and click Keep Denied
    emit({
      type: "turn_started",
      local_id: "conv-1",
      turn_id: "turn-deny",
      pid: 77,
    });
    emit({
      type: "turn_finished",
      local_id: "conv-1",
      turn_id: "turn-deny",
      status: "SUCCESS",
      usage: null,
      denied_actions: ["Bash"],
      error: null,
    });

    const keepDeniedBtn = root.querySelector<HTMLButtonElement>(
      "[data-action='keep-denied']",
    );
    expect(keepDeniedBtn).not.toBeNull();
    keepDeniedBtn!.click();
    expect(
      root.querySelector("[data-action='approve-retry-turbo']"),
    ).toBeNull();

    // Create/select a Not In Project conversation (project_id: null) while activeProjectId is still "proj-1"
    vi.mocked(client.createNewConversation).mockResolvedValueOnce({
      local_id: "conv-unscoped",
      agy_conversation_id: null,
      project_id: null,
      title: "Scratch Note",
      pinned: false,
      created_at_ms: Date.now(),
      updated_at_ms: Date.now(),
      model: "gemini-4-carbon-high",
      effort: "high",
      mode: "request-review",
      last_usage: null,
    });
    vi.mocked(client.getConversationTranscript).mockResolvedValueOnce({
      local_id: "conv-unscoped",
      turns: [],
    });
    // Add conv-unscoped via new-project-conv with empty project or trigger /clear after setting null? Better: inject ungrouped conv in bootstrap!
    document.body.innerHTML = `<div id="app"></div>`;
    const root2 = document.getElementById("app")!;
    const mock2 = createMockClient();
    const boot2 = await mock2.client.getBootstrapState();
    boot2.conversations.push({
      local_id: "conv-unscoped",
      agy_conversation_id: null,
      project_id: null,
      title: "Scratch Note",
      pinned: false,
      created_at_ms: Date.now(),
      updated_at_ms: Date.now() - 1000,
      model: "gemini-4-carbon-high",
      effort: "high",
      mode: "request-review",
      last_usage: null,
    });
    await mountApp(root2, mock2.client);
    // Active conversation starts as conv-1 (MuktOS); now click conv-unscoped (project_id: null)
    root2
      .querySelector<HTMLElement>("[data-conv-id='conv-unscoped']")!
      .click();
    await Promise.resolve();
    await Promise.resolve();
    expect(
      root2.querySelector(".rg-breadcrumb-proj")?.textContent,
    ).toBe("Workspace");
  });

  it("test_in_app_no_browser_login_banner_intercepts_send_and_completes_code_exchange", async () => {
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client } = createMockClient();

    client.probeAgyHealth = vi.fn().mockResolvedValue({
      found: true,
      binary_path: "/home/mukti/.gemini/bin/agy",
      version: "1.5.31",
      install_hint: "",
      authenticated: false,
    });
    client.startAgyLogin = vi
      .fn()
      .mockResolvedValue("https://accounts.google.com/o/oauth2/auth?state=abc");
    client.completeAgyLogin = vi.fn().mockResolvedValue({
      found: true,
      binary_path: "/home/mukti/.gemini/bin/agy",
      version: "1.5.31",
      install_hint: "",
      authenticated: true,
    });

    await mountApp(root, client);
    await Promise.resolve();
    await Promise.resolve();

    expect(root.textContent).toContain("One-Time Google Sign-In");

    // Attempting to send while unauthenticated intercepts sendChatMessage and starts no-browser login!
    const textarea = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
    textarea.value = "Hello from Nyarch";
    root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!.click();
    await Promise.resolve();
    await Promise.resolve();

    expect(client.sendChatMessage).not.toHaveBeenCalled();
    expect(client.startAgyLogin).toHaveBeenCalled();
    expect(root.textContent).toContain(
      "https://accounts.google.com/o/oauth2/auth?state=abc",
    );

    const codeInput = root.querySelector<HTMLInputElement>(
      "#agy-login-code-input",
    )!;
    codeInput.value = "4/mock-oauth-code";
    root
      .querySelector<HTMLButtonElement>("[data-action='submit-agy-login']")!
      .click();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();

    expect(client.completeAgyLogin).toHaveBeenCalledWith("4/mock-oauth-code");
    expect(root.textContent).not.toContain("One-Time Google Sign-In");
    // The intercepted prompt must automatically dispatch once sign-in completes!
    expect(client.sendChatMessage).toHaveBeenCalledWith(
      "conv-1",
      "Hello from Nyarch",
    );
    // Verify zero emojis exist anywhere in the rendered DOM text
    expect(/[\u{1F300}-\u{1FAFF}]/u.test(root.textContent || "")).toBe(false);
  });

  it("opens grouped Model menu without auto-selecting and lets user pick Thinking effort in submenu", async () => {
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client } = createMockClient();
    await mountApp(root, client);

    vi.mocked(client.updateConversationConfig).mockClear();
    vi.mocked(client.saveAppSettings).mockClear();

    const trigger = root.querySelector<HTMLButtonElement>("#composer-model-trigger")!;
    expect(trigger.textContent).toContain("Gemini 4 Carbon");
    expect(trigger.textContent).toContain("High");
    expect(root.querySelector(".rg-model-menu")).toBeNull();

    // Opening the menu must NOT close or commit a model change
    trigger.click();
    expect(root.querySelector(".rg-model-menu")).not.toBeNull();
    expect(client.updateConversationConfig).not.toHaveBeenCalled();
    expect(client.saveAppSettings).not.toHaveBeenCalled();

    // Families appear grouped (one row per family, not flattened)
    const familyRows = root.querySelectorAll("[data-model-family]");
    expect(familyRows.length).toBe(2);

    // Clicking a different family keeps the menu open and switches the Thinking effort submenu
    const hydrogenBtn = root.querySelector<HTMLButtonElement>(
      "[data-model-family='Gemini 4 Hydrogen']",
    )!;
    hydrogenBtn.click();
    expect(root.querySelector(".rg-model-menu")).not.toBeNull();
    expect(client.updateConversationConfig).not.toHaveBeenCalled();
    const submenu = root.querySelector(".rg-effort-submenu")!;
    expect(submenu.textContent).toContain("Thinking effort");
    expect(submenu.textContent).toContain("Medium");
    expect(submenu.textContent).toContain("Extra High");

    // Picking an explicit effort commits only on the active conversation and closes the menu
    submenu
      .querySelector<HTMLButtonElement>("[data-model-id='gemini-4-hydrogen-xhigh']")!
      .click();
    await Promise.resolve();
    await Promise.resolve();

    expect(client.updateConversationConfig).toHaveBeenCalledWith(
      "conv-1",
      "gemini-4-hydrogen-xhigh",
      "xhigh",
      "request-review",
    );
    expect(client.saveAppSettings).not.toHaveBeenCalled();
    expect(root.querySelector(".rg-model-menu")).toBeNull();
    expect(
      root.querySelector("#composer-model-trigger")?.textContent,
    ).toContain("Extra High");

    // Escape closes an open menu without mutating config; View Usage opens Models tab
    root.querySelector<HTMLButtonElement>("#composer-model-trigger")!.click();
    expect(root.querySelector(".rg-model-menu")).not.toBeNull();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(root.querySelector(".rg-model-menu")).toBeNull();

    root.querySelector<HTMLButtonElement>("#composer-model-trigger")!.click();
    root.querySelector<HTMLButtonElement>("[data-action='open-usage']")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(client.getUsage).toHaveBeenCalled();
    expect(root.querySelector(".rg-model-menu")).toBeNull();
    expect(root.textContent).toContain("Models & Quota");
    // Visual quota rings & cached quota cards render immediately on Models tab
    expect(root.querySelectorAll(".rg-quota-ring").length).toBeGreaterThanOrEqual(3);
    expect(root.textContent).toContain("63%");
  });

  it("shows instant Usage hover card from cached_usage and grouped Orchestrator submenu", async () => {
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client } = createMockClient();
    await mountApp(root, client);

    vi.mocked(client.getUsage).mockClear();
    root.querySelector<HTMLButtonElement>("#composer-model-trigger")!.click();

    // Hovering View Usage immediately opens the Usage card without calling blocking getUsage()
    const usageRow = root.querySelector<HTMLButtonElement>("[data-action='open-usage']")!;
    usageRow.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    const usageCard = root.querySelector(".rg-usage-submenu");
    expect(usageCard).not.toBeNull();
    expect(usageCard!.textContent).toContain("Gemini Models");
    expect(usageCard!.textContent).toContain("63% left");
    expect(usageCard!.textContent).toContain("90% left");
    expect(client.getUsage).not.toHaveBeenCalled();

    // Hovering/clicking Orchestrator opens its variant submenu (Gemini Neon / Gemini Carbon)
    const orchRow = root.querySelector<HTMLButtonElement>(
      "[data-model-submenu='__orchestrator__']",
    )!;
    orchRow.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    const orchSubmenu = root.querySelector(".rg-effort-submenu")!;
    expect(orchSubmenu.textContent).toContain("Gemini Neon");
    expect(orchSubmenu.textContent).toContain("Gemini Carbon");

    orchSubmenu
      .querySelector<HTMLButtonElement>("[data-model-id='gemini-pro-orchestrator']")!
      .click();
    await Promise.resolve();
    expect(client.updateConversationConfig).toHaveBeenCalledWith(
      "conv-1",
      "gemini-pro-orchestrator",
      "high",
      "request-review",
    );
    expect(
      root.querySelector("#composer-model-trigger")?.textContent,
    ).toContain("Orchestrator");
    expect(
      root.querySelector("#composer-model-trigger")?.textContent,
    ).toContain("Gemini Carbon");
  });

  it("renders Antigravity Settings parity tabs, clickable Account profile, and Token Analytics table", async () => {
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client } = createMockClient();

    client.probeAgyHealth = vi.fn().mockResolvedValue({
      found: true,
      binary_path: "/usr/bin/agy",
      version: "1.6.0",
      install_hint: "",
      authenticated: true,
      account_email: "fikorahmadika@gmail.com",
      detected_name: "Negeri Dongeng",
      avatar_url: "data:image/png;base64,iVBORw0KGgo=",
      plan_label: "Google Antigravity (Google OAuth)",
    });
    client.remoteControl = vi.fn().mockResolvedValue({
      running: true,
      raw_output: "Daemon status: active",
      instance_name: "mukti-radiant",
      signed_in_email: "fikorahmadika@gmail.com",
    });
    client.getTokenAnalytics = vi.fn().mockResolvedValue({
      fetched_at_ms: Date.now(),
      scanned_conversations: 42,
      last_24h: {
        input_tokens: 11_233_862,
        output_tokens: 935_830,
        cache_read_tokens: 127_471_991,
        direct_io_tokens: 12_169_692,
      },
      all_time: {
        input_tokens: 204_383_666,
        output_tokens: 23_323_419,
        cache_read_tokens: 3_672_565_192,
        direct_io_tokens: 227_707_085,
      },
      models: [
        {
          model: "gemini-4-carbon-high",
          input_tokens: 74_156_182,
          output_tokens: 10_063_232,
          cache_read_tokens: 1_772_562_444,
          direct_io_tokens: 84_219_414,
          share_fraction: 0.37,
        },
      ],
    });
    client.getCustomizations = vi.fn().mockResolvedValue({
      rules_tokens: 4639,
      skills_tokens: 19734,
      mcp_tokens: 11,
      token_budget: 20000,
      skills: [
        {
          name: "code-humanizer",
          description: "Structural cleanup skill",
          scope: "Global",
          estimated_tokens: 520,
        },
      ],
      rules: [
        {
          name: "user_global",
          scope: "Global",
          preview: "Operating policy",
          estimated_tokens: 4639,
        },
      ],
      plugins: [
        {
          name: "context7",
          version: "1.0.1",
          description: "Docs lookup plugin",
          source: "antigravity-plugins-partners",
          enabled: true,
        },
      ],
    });
    client.toggleAgyPlugin = vi.fn().mockResolvedValue({
      rules_tokens: 4639,
      skills_tokens: 19734,
      mcp_tokens: 11,
      token_budget: 20000,
      skills: [],
      rules: [],
      plugins: [
        {
          name: "context7",
          version: "1.0.1",
          description: "Docs lookup plugin",
          source: "antigravity-plugins-partners",
          enabled: false,
        },
      ],
    });
    client.logoutAgy = vi.fn().mockResolvedValue({
      found: true,
      binary_path: "/usr/bin/agy",
      version: "1.6.0",
      install_hint: "",
      authenticated: false,
      account_email: null,
      detected_name: "Mukti",
      plan_label: null,
    });

    await mountApp(root, client);
    await Promise.resolve();
    await Promise.resolve();

    root.querySelector<HTMLButtonElement>("[data-action='open-settings']")!.click();
    expect(root.textContent).toContain("Application");
    expect(root.textContent).toContain("Appearance");
    expect(root.textContent).toContain("Shortcuts");
    expect(root.textContent).toContain("Notifications");
    expect(root.textContent).toContain("Browser");
    expect(root.textContent).toContain("Conversations");

    // Bottom-left clickable Profile card shows Google name, avatar photo, and opens Account tab (without manual display name input)
    const accountCard = root.querySelector<HTMLButtonElement>(
      ".rg-modal-account-btn[data-settings-tab='account']",
    )!;
    expect(accountCard.textContent).toContain("Negeri Dongeng");
    expect(accountCard.textContent).toContain("fikorahmadika@gmail.com");
    expect(accountCard.querySelector("img.rg-profile-avatar-img")?.getAttribute("src")).toBe(
      "data:image/png;base64,iVBORw0KGgo=",
    );
    // Pinned close button lives inside .rg-modal-main outside the scrollable #settings-modal-body
    const closeBtn = root.querySelector<HTMLElement>(".rg-modal-main > .rg-modal-close");
    expect(closeBtn).not.toBeNull();
    expect(root.querySelector("#settings-modal-body .rg-modal-close")).toBeNull();

    accountCard.click();
    expect(root.querySelector("#settings-profile-name")).toBeNull();
    expect(root.textContent).toContain("Your plan: Google Antigravity");
    const bodyEl = root.querySelector<HTMLElement>("#settings-modal-body")!;
    bodyEl.scrollTop = 180;
    root.querySelector<HTMLButtonElement>("[data-action='toggle-telemetry']")!.click();
    await Promise.resolve();
    expect(root.querySelector<HTMLElement>("#settings-modal-body")?.scrollTop).toBe(180);

    root.querySelector<HTMLButtonElement>("[data-action='logout-agy']")!.click();
    await Promise.resolve();
    expect(client.logoutAgy).toHaveBeenCalled();

    // Conversations (Customizations) shows token bars + live plugin toggle
    root.querySelector<HTMLButtonElement>("[data-settings-tab='conversations']")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(root.textContent).toContain("code-humanizer");
    expect(root.textContent).toContain("context7");
    root.querySelector<HTMLButtonElement>("[data-action='toggle-agy-plugin']")!.click();
    await Promise.resolve();
    expect(client.toggleAgyPlugin).toHaveBeenCalledWith("context7", false);

    // Models & Quota renders structured Token Analytics table
    root.querySelector<HTMLButtonElement>("[data-settings-tab='models']")!.click();
    await Promise.resolve();
    await Promise.resolve();
    const table = root.querySelector("table.rg-analytics-table");
    expect(table).not.toBeNull();
    expect(table!.textContent).toContain("gemini-4-carbon-high");
    expect(table!.textContent).toContain("84,219,414");
    expect(root.textContent).toContain("227.7M");
    expect(/[\u{1F300}-\u{1FAFF}]/u.test(root.textContent || "")).toBe(false);
  });

  it("keeps floating Overview persistent until conversation switch or Right Side Panel opens live Background Task", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client, emit } = createMockClient();

    client.getConversationOverview = vi.fn().mockResolvedValue({
      subagents: [],
      brain_tasks: [],
      artifacts: [
        {
          filename: "design-plan.md",
          title: "Design Plan",
          summary: "Architecture overview",
          updated_at_ms: Date.now(),
          is_markdown: true,
        },
      ],
    });
    client.readConversationBrainItem = vi.fn().mockResolvedValue({
      path: "design-plan.md",
      content: "# Design Plan\nVerified content",
      truncated: false,
      size_bytes: 32,
    });

    const boot = await client.getBootstrapState();
    boot.conversations.push({
      local_id: "conv-2",
      agy_conversation_id: null,
      project_id: "proj-1",
      title: "Second Conversation",
      pinned: false,
      created_at_ms: Date.now(),
      updated_at_ms: Date.now() - 5000,
      model: "gemini-4-carbon-high",
      effort: "high",
      mode: "request-review",
      last_usage: null,
    });

    await mountApp(root, client);

    // Top-right ⋮ menu opens and closes cleanly on outside click
    root.querySelector<HTMLButtonElement>("[data-action='toggle-conv-menu']")!.click();
    expect(root.querySelector(".rg-conv-more-menu")).not.toBeNull();
    root.querySelector(".rg-chat-scroll")!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(root.querySelector(".rg-conv-more-menu")).toBeNull();

    // Opening Overview renders persistent panel
    root.querySelector<HTMLButtonElement>("[data-action='toggle-overview-panel']")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(root.querySelector(".rg-overview-floating")).not.toBeNull();
    expect(root.textContent).toContain("Design Plan");

    // Clicking inside chat or typing MUST NOT close Overview!
    root.querySelector(".rg-chat-scroll")!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    const composer = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
    composer.value = "Drafting while overview stays open";
    composer.dispatchEvent(new Event("input", { bubbles: true }));
    expect(root.querySelector(".rg-overview-floating")).not.toBeNull();

    // Live command running appears under Background Tasks inside Overview
    emit({
      type: "turn_started",
      local_id: "conv-1",
      turn_id: "turn-cmd",
      pid: 333,
    });
    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "turn-cmd",
      step: {
        step_index: 1,
        kind: "tool",
        status: "active",
        text: "",
        tool_name: "run_command",
        tool_params_json: JSON.stringify({ CommandLine: "cargo test --lib" }),
        tool_output: "compiling...",
        error_message: null,
        duration_seconds: null,
      },
      delta: null,
    });

    const taskBtn = root.querySelector<HTMLButtonElement>(
      ".rg-overview-floating [data-action='inspect-task'][data-task-id='live:turn-cmd:1:tool']",
    )!;
    expect(taskBtn).not.toBeNull();
    expect(taskBtn.textContent).toContain("running");

    // Clicking the live Background Task closes Overview, opens Right Side Panel (Tasks), and streams output live!
    taskBtn.click();
    expect(root.querySelector(".rg-overview-floating")).toBeNull();
    expect(root.querySelector(".rg-drawer")).not.toBeNull();
    expect(root.querySelector("#right-panel-task-output")?.textContent).toContain("compiling...");

    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "turn-cmd",
      step: {
        step_index: 1,
        kind: "tool",
        status: "done",
        text: "",
        tool_name: "run_command",
        tool_params_json: JSON.stringify({ CommandLine: "cargo test --lib" }),
        tool_output: "compiling...\ntest result: ok. 12 passed",
        error_message: null,
        duration_seconds: 1.8,
      },
      delta: null,
    });
    expect(root.querySelector("#right-panel-task-output")?.textContent).toContain("test result: ok. 12 passed");

    // Clicking an Artifact inside Overview (after reopening Overview) loads its Markdown in Right Side Panel
    root.querySelector<HTMLButtonElement>("[data-action='toggle-overview-panel']")!.click();
    expect(root.querySelector(".rg-overview-floating")).not.toBeNull();
    // Switching conversation automatically closes Overview
    root.querySelector<HTMLElement>("[data-action='select-conv'][data-conv-id='conv-2']")!.click();
    await Promise.resolve();
    expect(root.querySelector(".rg-overview-floating")).toBeNull();
    vi.unstubAllGlobals();
  });

  it("renders real Remote Control QR lightbox with AccountChooser URL, saves device name, shows excluded skills & composer popovers", async () => {
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client } = createMockClient();

    const fullRemoteUrl =
      "https://accounts.google.com/AccountChooser?Email=fikorahmadika%40gmail.com&continue=https%3A%2F%2Fantigravity.google.com%2Fr%2Fddb23bf0-8b90-4e0b-a0dc-9e4952657081-v2";
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });

    client.probeAgyHealth = vi.fn().mockResolvedValue({
      found: true,
      binary_path: "/usr/bin/agy",
      version: "1.6.0",
      install_hint: "",
      authenticated: true,
      account_email: "fikorahmadika@gmail.com",
      detected_name: "Negeri Dongeng",
      avatar_url: "data:image/png;base64,iVBORw0KGgo=",
      plan_label: "Google Antigravity (Google OAuth)",
    });
    client.remoteControl = vi.fn().mockResolvedValue({
      running: true,
      raw_output: "Daemon status: active",
      instance_name: "mukti-radiant",
      signed_in_email: "fikorahmadika@gmail.com",
      remote_id: "ddb23bf0-8b90-4e0b-a0dc-9e4952657081-v2",
      remote_url: fullRemoteUrl,
    });
    client.setRemoteDeviceName = vi.fn().mockImplementation(async (name: string) => ({
      running: true,
      raw_output: "Daemon status: active",
      instance_name: name,
      signed_in_email: "fikorahmadika@gmail.com",
      remote_id: "ddb23bf0-8b90-4e0b-a0dc-9e4952657081-v2",
      remote_url: fullRemoteUrl,
    }));
    client.getCustomizations = vi.fn().mockResolvedValue({
      rules_tokens: 4639,
      skills_tokens: 19680,
      mcp_tokens: 11,
      token_budget: 20000,
      skills: [
        {
          name: "active-skill",
          description: "Included manifest",
          scope: "Global",
          estimated_tokens: 120,
          excluded: false,
        },
        {
          name: "huge-skill",
          description: "Overflowing manifest",
          scope: "Global",
          estimated_tokens: 1400,
          excluded: true,
        },
      ],
      rules: [
        {
          name: "user_global",
          scope: "Global",
          preview: "Operating policy",
          estimated_tokens: 4639,
        },
      ],
      plugins: [],
    });

    await mountApp(root, client);
    await Promise.resolve();
    await Promise.resolve();

    // Open Settings -> Application
    root.querySelector<HTMLButtonElement>("[data-action='open-settings']")!.click();
    root.querySelector<HTMLButtonElement>("[data-settings-tab='application']")!.click();

    const devInput = root.querySelector<HTMLInputElement>("#settings-remote-device-name")!;
    expect(devInput.value).toBe("mukti-radiant");
    devInput.value = "mukti-workstation";
    root.querySelector<HTMLButtonElement>("[data-action='save-remote-device-name']")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(client.setRemoteDeviceName).toHaveBeenCalledWith("mukti-workstation");
    expect(
      root.querySelector<HTMLInputElement>("#settings-remote-device-name")?.value,
    ).toBe("mukti-workstation");

    // Inline QR renders a real QR <path> and opens the centered lightbox modal
    const qrBadge = root.querySelector<HTMLButtonElement>(".rg-qr-badge[data-action='open-remote-qr-modal']")!;
    expect(qrBadge.querySelector("svg.rg-qr-svg path")).not.toBeNull();
    qrBadge.click();

    const qrCard = root.querySelector(".rg-qr-modal-card")!;
    expect(qrCard).not.toBeNull();
    expect(qrCard.textContent).toContain("Open in Remote Control");
    expect(qrCard.textContent).toContain(fullRemoteUrl);
    expect(qrCard.querySelector("svg.rg-qr-svg-large path")).not.toBeNull();

    qrCard.querySelector<HTMLButtonElement>("[data-action='copy-remote-url']")!.click();
    await Promise.resolve();
    expect(writeText).toHaveBeenCalledWith(fullRemoteUrl);

    // Escape closes QR lightbox without closing Settings
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(root.querySelector(".rg-qr-modal-card")).toBeNull();
    expect(root.querySelector(".rg-modal")).not.toBeNull();

    // Switch to Conversations -> verify breakdown rows and Excluded badge
    root.querySelector<HTMLButtonElement>("[data-settings-tab='conversations']")!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(root.textContent).toContain("Rules (4,639 tokens)");
    expect(root.textContent).toContain("Skills (19,680 tokens)");
    expect(root.textContent).toContain("1 active, 1 excluded");
    expect(root.textContent).toContain("Mcp Tools (11 tokens)");
    expect(root.querySelector(".rg-status-pill.is-warn")?.textContent).toBe("Excluded");

    // Close Settings and test Antigravity-style Composer Mode & Add Context popovers
    root.querySelector<HTMLButtonElement>("[data-action='close-settings']")!.click();
    root.querySelector<HTMLButtonElement>("#composer-mode-trigger")!.click();
    expect(root.querySelector(".rg-mode-menu")?.textContent).toContain("This Conversation");
    root
      .querySelector<HTMLButtonElement>("[data-action='pick-composer-mode'][data-mode-value='turbo']")!
      .click();
    await Promise.resolve();
    expect(client.updateConversationConfig).toHaveBeenCalledWith(
      "conv-1",
      "gemini-4-carbon-high",
      "high",
      "turbo",
    );

    root.querySelector<HTMLButtonElement>("[data-action='toggle-context-menu']")!.click();
    const ctxMenu = root.querySelector(".rg-context-menu")!;
    expect(ctxMenu.textContent).toContain("Add Context");
    expect(ctxMenu.textContent).toContain("Files");
    expect(ctxMenu.textContent).toContain("Mentions");
    expect(ctxMenu.textContent).toContain("Actions");

    expect(/[\u{1F300}-\u{1FAFF}]/u.test(root.textContent || "")).toBe(false);
  });

  it("shows sidebar running spinner, continuous live turn progress across DONE steps, and restores undone prompt into composer", async () => {
    const root = document.createElement("div");
    const { client, emit } = createMockClient();
    const prevTurn = {
      turn_id: "turn-old",
      user_text: "Previous question",
      created_at_ms: Date.now() - 120_000,
      steps: [
        {
          step_index: 1,
          kind: "agent-response" as const,
          status: "done" as const,
          text: "Previous answer",
          tool_name: null,
          tool_params_json: null,
          error_message: null,
          duration_seconds: null,
        },
      ],
      usage: null,
      denied_actions: [],
    };
    client.getConversationTranscript = vi.fn().mockResolvedValue({
      local_id: "conv-1",
      turns: [prevTurn],
    });
    client.sendChatMessage = vi.fn().mockResolvedValue("turn-live-1");
    client.undoConversationTurn = vi.fn().mockResolvedValue({
      transcript: {
        local_id: "conv-1",
        turns: [prevTurn],
      },
      restored_prompt: "Run slow build check",
    });

    await mountApp(root, client);
    await Promise.resolve();
    await Promise.resolve();

    // Idle sidebar shows relative age, no spinner
    const convRowBefore = root.querySelector(".rg-conv-item[data-conv-id='conv-1']")!;
    expect(convRowBefore.querySelector(".rg-conv-age")).not.toBeNull();
    expect(convRowBefore.querySelector(".rg-conv-running")).toBeNull();

    // Send a prompt -> turn enters in-flight state
    const input = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
    input.value = "Run slow build check";
    root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!.click();
    await Promise.resolve();
    await Promise.resolve();

    // Sidebar replaces timestamp with icon-only animated Running indicator
    const convRowRunning = root.querySelector(".rg-conv-item[data-conv-id='conv-1']")!;
    expect(convRowRunning.querySelector(".rg-conv-age")).toBeNull();
    expect(convRowRunning.querySelector(".rg-conv-running .rg-conv-running-icon")).not.toBeNull();
    expect(convRowRunning.querySelector(".rg-conv-running")?.getAttribute("aria-label")).toBe("Running");

    // Continuous progress bar stays visible before steps arrive
    expect(root.querySelector("#live-turn-progress-label")?.textContent).toBe(
      "Starting turn...",
    );

    // Emit active tool step, then transition it to DONE while still in-flight
    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "turn-live-1",
      delta: null,
      step: {
        step_index: 1,
        kind: "tool",
        status: "active",
        text: "",
        tool_name: "run_command",
        tool_params_json: "{}",
        tool_output: "Running...",
        error_message: null,
        duration_seconds: null,
      },
    });
    expect(root.querySelector("#live-turn-progress-label")?.textContent).toBe(
      "Running run_command...",
    );

    emit({
      type: "step_delta",
      local_id: "conv-1",
      turn_id: "turn-live-1",
      delta: null,
      step: {
        step_index: 1,
        kind: "tool",
        status: "done",
        text: "",
        tool_name: "run_command",
        tool_params_json: "{}",
        tool_output: "ok",
        error_message: null,
        duration_seconds: 1.2,
      },
    });
    // Progress bar MUST remain visible and indicate active continuation even after step 1 is DONE
    expect(root.querySelector("#live-turn-progress-bar")).not.toBeNull();
    expect(root.querySelector("#live-turn-progress-label")?.textContent).toBe(
      "Processing run_command result...",
    );

    // Finish turn -> sidebar reverts to timestamp & progress bar disappears
    emit({
      type: "turn_finished",
      local_id: "conv-1",
      turn_id: "turn-live-1",
      status: "SUCCESS",
      usage: null,
      denied_actions: [],
      error: null,
    });
    expect(root.querySelector("#live-turn-progress-bar")).toBeNull();
    expect(
      root.querySelector(".rg-conv-item[data-conv-id='conv-1'] .rg-conv-running"),
    ).toBeNull();
    expect(
      root.querySelector(".rg-conv-item[data-conv-id='conv-1'] .rg-conv-age"),
    ).not.toBeNull();

    // Click Undo on the sent turn -> opens confirmation dialog before executing undo
    const undoBtn = root.querySelector<HTMLButtonElement>(
      "[data-action='undo-turn'][data-turn-id='turn-live-1']",
    )!;
    undoBtn.click();
    expect(root.querySelector("#undo-confirm-modal-slot .rg-confirm-modal")).not.toBeNull();
    expect(client.undoConversationTurn).not.toHaveBeenCalled();

    root.querySelector<HTMLButtonElement>("[data-action='confirm-undo-turn']")!.click();
    await Promise.resolve();
    await Promise.resolve();

    expect(client.undoConversationTurn).toHaveBeenCalledWith(
      "conv-1",
      "turn-live-1",
      "Run slow build check",
    );
    expect(root.querySelectorAll(".rg-turn").length).toBe(1);
    expect(root.querySelector<HTMLTextAreaElement>("#composer-input")?.value).toBe(
      "Run slow build check",
    );
  });

  it("shows blue unread dot on background completion until opened, then live-ticks relative age", async () => {
    vi.useFakeTimers();
    const t0 = new Date("2026-12-27T10:00:00Z").getTime();
    vi.setSystemTime(t0);
    let unmount: (() => void) | null = null;
    try {
      document.body.innerHTML = `<div id="app"></div>`;
      const root = document.getElementById("app")!;
      const { client, emit } = createMockClient();
      const boot = await client.getBootstrapState();
      boot.conversations.push({
        local_id: "conv-bg",
        agy_conversation_id: null,
        project_id: "proj-1",
        title: "Background Task",
        pinned: false,
        created_at_ms: t0 - 10_000,
        updated_at_ms: t0 - 10_000,
        model: "gemini-4-carbon-high",
        effort: "high",
        mode: "request-review",
        last_usage: null,
      });

      unmount = await mountApp(root, client);
      await Promise.resolve();
      await Promise.resolve();

      // Background conversation starts running while conv-1 stays active
      emit({
        type: "turn_started",
        local_id: "conv-bg",
        turn_id: "turn-bg-1",
        pid: 888,
      });
      const bgRunning = root.querySelector(".rg-conv-item[data-conv-id='conv-bg']")!;
      expect(bgRunning.querySelector(".rg-conv-running .rg-conv-running-icon")).not.toBeNull();
      expect(bgRunning.querySelector(".rg-conv-unread-dot")).toBeNull();

      // Finishes in background -> blue unread dot replaces loading icon & timestamp
      const finishTime = Date.now();
      emit({
        type: "turn_finished",
        local_id: "conv-bg",
        turn_id: "turn-bg-1",
        status: "SUCCESS",
        usage: null,
        denied_actions: [],
        error: null,
      });
      const bgUnread = root.querySelector(".rg-conv-item[data-conv-id='conv-bg']")!;
      expect(bgUnread.querySelector(".rg-conv-running")).toBeNull();
      expect(bgUnread.querySelector(".rg-conv-unread-dot")).not.toBeNull();
      expect(bgUnread.querySelector(".rg-conv-age")).toBeNull();

      // Opening the unread conversation clears the blue dot and shows "now"
      bgUnread.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await Promise.resolve();
      await Promise.resolve();

      const bgOpened = root.querySelector(".rg-conv-item[data-conv-id='conv-bg']")!;
      expect(bgOpened.querySelector(".rg-conv-unread-dot")).toBeNull();
      const ageEl = bgOpened.querySelector<HTMLElement>(".rg-conv-age[data-age-ts]")!;
      expect(ageEl).not.toBeNull();
      expect(ageEl.textContent).toBe("now");

      // Advance clock by 65s -> 30s live tick updates "now" -> "1m" in place
      vi.setSystemTime(finishTime + 65_000);
      vi.advanceTimersByTime(30_000);
      expect(
        root.querySelector(".rg-conv-item[data-conv-id='conv-bg'] .rg-conv-age")?.textContent,
      ).toBe("1m");
    } finally {
      unmount?.();
      vi.useRealTimers();
    }
  });

  it("groups tools into flat Antigravity activity rows and ticks continuous elapsed progress across steps", async () => {
    vi.useFakeTimers();
    const t0 = new Date("2026-12-27T11:00:00Z").getTime();
    vi.setSystemTime(t0);
    let unmount: (() => void) | null = null;
    try {
      document.body.innerHTML = `<div id="app"></div>`;
      const root = document.getElementById("app")!;
      const { client, emit } = createMockClient();
      client.sendChatMessage = vi.fn().mockResolvedValue("turn-act-1");

      unmount = await mountApp(root, client);
      await Promise.resolve();
      await Promise.resolve();

      const input = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      input.value = "Inspect and update files";
      root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!.click();
      await Promise.resolve();
      await Promise.resolve();

      // Sent prompt exposes Undo + Copy on hover while AI footer Copy/tokens stay hidden
      expect(
        root.querySelector(".rg-user-msg-row [data-action='undo-turn'][data-turn-id='turn-act-1']"),
      ).not.toBeNull();
      expect(
        root.querySelector(".rg-user-msg-row [data-action='copy-turn']"),
      ).not.toBeNull();
      expect(root.querySelector(".rg-turn-footer [data-action='copy-turn']")).toBeNull();
      expect(root.querySelector("#live-turn-elapsed")?.textContent).toBe("0s");

      vi.advanceTimersByTime(3000);
      expect(root.querySelector("#live-turn-elapsed")?.textContent).toBe("3s");

      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "turn-act-1",
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "done",
          text: "",
          tool_name: "read_file",
          tool_params_json: JSON.stringify({
            Path: "/home/mukti/Projects/RustGravity/src/state.ts",
            StartLine: 1,
            EndLine: 316,
          }),
          tool_output: "export interface AppState {}",
          error_message: null,
          duration_seconds: 0.4,
        },
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "turn-act-1",
        delta: null,
        step: {
          step_index: 2,
          kind: "tool",
          status: "done",
          text: "",
          tool_name: "run_command",
          tool_params_json: JSON.stringify({
            CommandLine: "find . -maxdepth 2",
            toolSummary: "List project files",
          }),
          tool_output: "src/",
          error_message: null,
          duration_seconds: 0.8,
        },
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "turn-act-1",
        delta: null,
        step: {
          step_index: 3,
          kind: "tool",
          status: "done",
          text: "",
          tool_name: "edit_file",
          tool_params_json: JSON.stringify({ Path: "src/ui/chat.ts" }),
          tool_output: "Edited",
          error_message: null,
          duration_seconds: 0.5,
        },
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "turn-act-1",
        delta: null,
        step: {
          step_index: 4,
          kind: "tool",
          status: "active",
          text: "",
          tool_name: "write_file",
          tool_params_json: JSON.stringify({ Path: "src/new_helper.ts" }),
          tool_output: null,
          error_message: null,
          duration_seconds: null,
        },
      });

      expect(root.querySelectorAll(".rg-step-card").length).toBe(0);
      const group = root.querySelector(".rg-activity-group")!;
      expect(group).not.toBeNull();
      const rows = group.querySelectorAll(".rg-step-row");
      expect(rows.length).toBe(4);
      expect(rows[0].textContent).toContain("Analyzed");
      expect(rows[0].textContent).toContain("ts");
      expect(rows[0].textContent).toContain("state.ts");
      expect(rows[0].textContent).toContain("#L1-316");
      expect(rows[1].textContent).toContain("Ran");
      expect(rows[1].textContent).toContain("List project files");
      expect(rows[2].textContent).toContain("Edited");
      expect(rows[2].textContent).toContain("chat.ts");
      expect(rows[3].textContent).toContain("Created");
      expect(rows[3].textContent).toContain("new_helper.ts");

      // Advance timer while still in flight -> live elapsed keeps ticking
      vi.advanceTimersByTime(2000);
      expect(root.querySelector("#live-turn-elapsed")?.textContent).toBe("5s");

      // Finish turn -> live progress disappears, Copy appears, Worked for 5s shown
      emit({
        type: "turn_finished",
        local_id: "conv-1",
        turn_id: "turn-act-1",
        status: "SUCCESS",
        usage: null,
        denied_actions: [],
        error: null,
      });

      expect(root.querySelector("#live-turn-progress-bar")).toBeNull();
      expect(root.querySelector("[data-action='copy-turn']")).not.toBeNull();
      expect(root.querySelector(".rg-activity-group summary")?.textContent).toContain(
        "Worked for 5s",
      );
    } finally {
      unmount?.();
      vi.useRealTimers();
    }
  });

  it("test_queue_panel_renders_above_composer_box_with_full_text_edit_and_trash_actions", async () => {
    const { client, emit } = createMockClient();
    let resolveFirst!: (turnId: string) => void;
    client.sendChatMessage = vi.fn().mockImplementation(
      () =>
        new Promise<string>((resolve) => {
          resolveFirst = resolve;
        }),
    );

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      const input = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      input.value = "First active prompt";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const fullQueuedPrompt =
        "Please refactor the entire authentication middleware and update tests for token expiry edge cases";
      const inputDuringRun =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      inputDuringRun.value = fullQueuedPrompt;
      inputDuringRun.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const wrap = root.querySelector<HTMLElement>(".rg-composer-wrap")!;
      const box = root.querySelector<HTMLElement>(".rg-composer-box")!;
      const panel = root.querySelector<HTMLElement>(".rg-queue-panel")!;
      expect(wrap).toBeTruthy();
      expect(box).toBeTruthy();
      expect(panel).toBeTruthy();
      expect(box.querySelector(".rg-queue-panel")).toBeNull();
      expect(
        panel.compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();

      const itemText =
        panel.querySelector<HTMLElement>(".rg-queue-item-text")?.textContent ||
        panel.textContent ||
        "";
      expect(itemText).toContain(fullQueuedPrompt);
      expect(panel.querySelector("[data-action='edit-queued']")).toBeTruthy();
      expect(panel.querySelector("[data-action='remove-queued']")).toBeTruthy();

      panel
        .querySelector<HTMLButtonElement>("[data-action='edit-queued']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const editedInput =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      expect(editedInput.value).toBe(fullQueuedPrompt);
      expect(document.activeElement?.id).toBe("composer-input");
      expect(root.querySelector(".rg-queue-panel")).toBeNull();

      editedInput.value = `${fullQueuedPrompt} with audit logging`;
      editedInput.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const reQueuedPanel = root.querySelector<HTMLElement>(".rg-queue-panel")!;
      expect(reQueuedPanel).toBeTruthy();
      expect(reQueuedPanel.textContent).toContain(
        `${fullQueuedPrompt} with audit logging`,
      );

      reQueuedPanel
        .querySelector<HTMLButtonElement>("[data-action='remove-queued']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();
      expect(root.querySelector(".rg-queue-panel")).toBeNull();

      resolveFirst("turn-1");
      emit({
        type: "turn_finished",
        local_id: "conv-1",
        turn_id: "turn-1",
        status: "SUCCESS",
        usage: null,
        denied_actions: [],
        error: null,
      });
      await Promise.resolve();
    } finally {
      unmount();
    }
  });

  it("test_edit_queued_and_undo_preserve_sequential_drafts_in_lifo_stash_and_isolate_per_conversation", async () => {
    const { client } = createMockClient();
    const boot = await client.getBootstrapState();
    boot.conversations.push({
      local_id: "conv-2",
      agy_conversation_id: "agy-2",
      title: "Second Conv",
      project_id: "proj-1",
      pinned: false,
      model: "gemini-4-carbon-high",
      effort: "high",
      mode: "request-review",
      created_at_ms: 1000,
      updated_at_ms: 1900,
      last_usage: null,
    });
    client.sendChatMessage = vi.fn().mockImplementation(() => new Promise(() => {}));
    client.undoConversationTurn = vi.fn().mockResolvedValue({
      transcript: { local_id: "conv-1", turns: [] },
      restored_prompt: "Turn one prompt",
    });
    client.getConversationTranscript = vi
      .fn()
      .mockImplementation(async (convId: string) => ({
        local_id: convId,
        turns: [],
      }));

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      const inp1 = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      inp1.value = "Turn one prompt";
      inp1.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const inp2 = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      inp2.value = "Queued item A";
      inp2.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const inp3 = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      inp3.value = "Draft one";
      inp3.dispatchEvent(new Event("input", { bubbles: true }));
      await Promise.resolve();

      root
        .querySelector<HTMLButtonElement>("[data-action='edit-queued']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("Queued item A");
      expect(
        root.querySelector<HTMLElement>(".rg-draft-stash-bar")?.textContent,
      ).toContain("Draft one");

      root
        .querySelector<HTMLButtonElement>("[data-action='undo-turn']")!
        .click();
      root
        .querySelector<HTMLButtonElement>("[data-action='confirm-undo-turn']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("Turn one prompt");
      expect(
        root.querySelector<HTMLElement>(".rg-draft-stash-bar")?.textContent,
      ).toContain("Queued item A");

      root
        .querySelector<HTMLButtonElement>(
          "[data-action='restore-stashed-draft']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();
      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("Queued item A");
      expect(
        root.querySelector<HTMLElement>(".rg-draft-stash-bar")?.textContent,
      ).toContain("Turn one prompt");

      root
        .querySelector<HTMLButtonElement>(
          "[data-action='dismiss-stashed-draft']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();
      expect(
        root.querySelector<HTMLElement>(".rg-draft-stash-bar")?.textContent,
      ).toContain("Draft one");

      root
        .querySelector<HTMLElement>(
          "[data-action='select-conv'][data-conv-id='conv-2']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("");
      expect(root.querySelector(".rg-draft-stash-bar")).toBeNull();

      const conv2Inp =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      conv2Inp.value = "Draft in conv-2";
      conv2Inp.dispatchEvent(new Event("input", { bubbles: true }));
      await Promise.resolve();

      root
        .querySelector<HTMLElement>(
          "[data-action='select-conv'][data-conv-id='conv-1']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("Queued item A");
      expect(
        root.querySelector<HTMLElement>(".rg-draft-stash-bar")?.textContent,
      ).toContain("Draft one");
    } finally {
      unmount();
    }
  });

  it("test_async_undo_mid_switch_isolates_drafts_and_prevents_focus_or_stash_leak", async () => {
    const { client } = createMockClient();
    const boot = await client.getBootstrapState();
    boot.conversations.push({
      local_id: "conv-2",
      agy_conversation_id: "agy-2",
      title: "Second Conv",
      project_id: "proj-1",
      pinned: false,
      model: "gemini-4-carbon-high",
      effort: "high",
      mode: "request-review",
      created_at_ms: 1000,
      updated_at_ms: 2100,
      last_usage: null,
    });
    // Put conv-1 first in list so initial selection is conv-1
    client.getConversationTranscript = vi
      .fn()
      .mockImplementation(async (convId: string) =>
        convId === "conv-2"
          ? {
              local_id: "conv-2",
              turns: [
                {
                  turn_id: "turn-2-1",
                  user_text: "Prompt two",
                  created_at_ms: 2050,
                  steps: [
                    {
                      step_index: 1,
                      kind: "agent-response",
                      status: "done",
                      text: "Answer two",
                      tool_name: null,
                      tool_params_json: null,
                      tool_output: null,
                      error_message: null,
                      duration_seconds: 1,
                    },
                  ],
                  usage: null,
                  denied_actions: [],
                },
              ],
            }
          : { local_id: convId, turns: [] },
      );

    let resolveUndo!: (val: {
      transcript: { local_id: string; turns: [] };
      restored_prompt: string;
    }) => void;
    client.undoConversationTurn = vi.fn().mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveUndo = resolve;
        }),
    );

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      const conv1Inp =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      conv1Inp.value = "Active draft on conv-1";
      conv1Inp.dispatchEvent(new Event("input", { bubbles: true }));

      root
        .querySelector<HTMLElement>(
          "[data-action='select-conv'][data-conv-id='conv-2']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const conv2Inp =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      conv2Inp.value = "In-progress draft conv-2";
      conv2Inp.dispatchEvent(new Event("input", { bubbles: true }));

      // Trigger async Undo on conv-2 (confirm dialog -> confirm)
      root
        .querySelector<HTMLButtonElement>(
          "[data-action='undo-turn'][data-turn-id='turn-2-1']",
        )!
        .click();
      root
        .querySelector<HTMLButtonElement>("[data-action='confirm-undo-turn']")!
        .click();
      await Promise.resolve();

      // Switch back to conv-1 BEFORE undoConversationTurn resolves
      root
        .querySelector<HTMLElement>(
          "[data-action='select-conv'][data-conv-id='conv-1']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const backToConv1Inp =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      backToConv1Inp.value = "Still typing in conv-1";
      backToConv1Inp.dispatchEvent(new Event("input", { bubbles: true }));

      resolveUndo({
        transcript: { local_id: "conv-2", turns: [] },
        restored_prompt: "Prompt two",
      });
      await Promise.resolve();
      await Promise.resolve();

      // conv-1 draft must stay untouched & conv-1 must not show conv-2 stash or undo prompt
      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("Still typing in conv-1");
      expect(root.querySelector(".rg-draft-stash-bar")).toBeNull();
      expect(
        root.querySelector(".rg-conv-item.is-active")?.getAttribute("data-conv-id"),
      ).toBe("conv-1");

      // Switching to conv-2 reveals restored prompt and stashed draft for conv-2
      root
        .querySelector<HTMLElement>(
          "[data-action='select-conv'][data-conv-id='conv-2']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("Prompt two");
      expect(
        root.querySelector<HTMLElement>(".rg-draft-stash-bar")?.textContent,
      ).toContain("In-progress draft conv-2");
    } finally {
      unmount();
    }
  });

  it("test_undo_in_flight_keeps_queue_and_inplace_delta_plus_bg_finish_preserve_open_details", async () => {
    const { client, emit } = createMockClient();
    const boot = await client.getBootstrapState();
    boot.conversations.push({
      local_id: "conv-bg-2",
      agy_conversation_id: "agy-bg-2",
      title: "BG Conv",
      project_id: "proj-1",
      pinned: false,
      model: "gemini-4-carbon-high",
      effort: "high",
      mode: "request-review",
      created_at_ms: 1000,
      updated_at_ms: 1800,
      last_usage: null,
    });
    client.sendChatMessage = vi.fn().mockImplementation(() => new Promise(() => {}));
    client.undoConversationTurn = vi.fn().mockResolvedValue({
      transcript: { local_id: "conv-1", turns: [] },
      restored_prompt: "Active turn prompt",
    });

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      const inp = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      inp.value = "Active turn prompt";
      inp.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      const realTurnId = root
        .querySelector<HTMLElement>("[data-turn-id]")!
        .getAttribute("data-turn-id")!;

      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: realTurnId,
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "active",
          text: "",
          tool_name: "read_file",
          tool_params_json: JSON.stringify({
            TargetFile: "src/main.ts",
            StartLine: 1,
            EndLine: 10,
          }),
          tool_output: "Reading...",
          error_message: null,
          duration_seconds: null,
        },
      });

      const stepRow = root.querySelector<HTMLDetailsElement>(".rg-step-row")!;
      stepRow.open = true;

      // Update SAME step in-place -> <details>.open stays true and summary title updates
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: realTurnId,
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "done",
          text: "",
          tool_name: "read_file",
          tool_params_json: JSON.stringify({
            TargetFile: "src/main.ts",
            StartLine: 1,
            EndLine: 99,
          }),
          tool_output: "Completed read",
          error_message: null,
          duration_seconds: 0.4,
        },
      });

      const sameStepRow =
        root.querySelector<HTMLDetailsElement>(".rg-step-row")!;
      expect(sameStepRow).toBe(stepRow);
      expect(sameStepRow.open).toBe(true);
      expect(
        sameStepRow.querySelector("summary")?.getAttribute("title"),
      ).toContain("src/main.ts");
      expect(sameStepRow.textContent).toContain("#L1-99");

      // Background conversation runs and finishes -> active chat DOM NOT rebuilt (open preserved)
      emit({
        type: "turn_started",
        local_id: "conv-bg-2",
        turn_id: "turn-bg-2",
        pid: 999,
      });
      emit({
        type: "turn_finished",
        local_id: "conv-bg-2",
        turn_id: "turn-bg-2",
        status: "SUCCESS",
        usage: null,
        denied_actions: [],
        error: null,
      });

      expect(root.querySelector<HTMLDetailsElement>(".rg-step-row")).toBe(
        stepRow,
      );
      expect(
        root.querySelector<HTMLDetailsElement>(".rg-step-row")?.open,
      ).toBe(true);

      // Queue prompt while conv-1 is still in-flight, then Undo in-flight turn -> queued NOT dequeued
      const qInp = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      qInp.value = "Queued after undo";
      qInp.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(client.sendChatMessage).toHaveBeenCalledTimes(1);

      root
        .querySelector<HTMLButtonElement>("[data-action='undo-turn']")!
        .click();
      root
        .querySelector<HTMLButtonElement>("[data-action='confirm-undo-turn']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(root.querySelector("#live-turn-progress-bar")).toBeNull();
      expect(
        root.querySelector(".rg-conv-item[data-conv-id='conv-1'] .rg-conv-running"),
      ).toBeNull();
      expect(
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.value,
      ).toBe("Active turn prompt");
      expect(
        root.querySelector<HTMLElement>(".rg-queue-panel")?.textContent,
      ).toContain("Queued after undo");
      expect(client.sendChatMessage).toHaveBeenCalledTimes(1);
    } finally {
      unmount();
    }
  });

  it("test_gemini_neon_medium_alias_tasks_drawer_refresh_and_ctrl_alt_o_overview", async () => {
    const { client } = createMockClient();
    const boot = await client.getBootstrapState();
    boot.models = [
      {
        id: "gemini-4-carbon-high",
        display_name: "Gemini Carbon (High)",
        family_label: "Gemini Carbon",
        effort: "high",
      },
      {
        id: "gemini-4-neon-low",
        display_name: "Gemini Neon (Low)",
        family_label: "Gemini Neon",
        effort: "low",
      },
      {
        id: "gemini-4-neon-medium",
        display_name: "Gemini Neon (Medium)",
        family_label: "Gemini Neon",
        effort: "medium",
      },
      {
        id: "gemini-4-neon-high",
        display_name: "Gemini Neon (High)",
        family_label: "Gemini Neon",
        effort: "high",
      },
    ];
    client.refreshModels = vi.fn().mockResolvedValue(boot.models);
    // Simulate bare model alias (`gemini-4-neon`) + `medium` effort from CLI/Issue #1
    boot.conversations[0].model = "gemini-4-neon";
    boot.conversations[0].effort = "medium";
    boot.settings.default_model = "gemini-4-neon";
    boot.settings.default_effort = "medium";

    client.getConversationOverview = vi.fn().mockResolvedValue({
      artifacts: [],
      brain_tasks: [
        {
          id: "Brain Task A",
          filename: "task_a.md",
          preview_line: "Synced task log",
        },
      ],
      subagents: [],
    });

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      // Model pill must resolve bare `gemini-4-neon` + `medium` to `Gemini Neon` + `Medium`
      const trigger = root.querySelector("#composer-model-trigger")!;
      expect(trigger.textContent).toContain("Gemini Neon");
      expect(trigger.textContent).toContain("Medium");

      // Opening Settings -> Models selects `gemini-4-neon-medium`
      root
        .querySelector<HTMLButtonElement>("[data-action='open-settings']")!
        .click();
      root
        .querySelector<HTMLElement>("[data-settings-tab='models']")!
        .click();
      const sel = root.querySelector<HTMLSelectElement>(
        "#settings-default-model",
      )!;
      expect(sel.value).toBe("gemini-4-neon-medium");

      // Switching Right Side Panel to Tasks must render brain tasks once getConversationOverview resolves
      root
        .querySelector<HTMLButtonElement>("[data-action='close-settings']")!
        .click();
      root
        .querySelector<HTMLButtonElement>("[data-action='toggle-diff-drawer']")!
        .click();
      await Promise.resolve();
      root
        .querySelector<HTMLButtonElement>(
          "[data-action='switch-right-tab'][data-right-tab='tasks']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(root.querySelector(".rg-drawer")?.textContent).toContain(
        "Brain Task A",
      );

      // Ctrl+Alt+O closes drawer & opens overview while loading conversation overview
      vi.mocked(client.getConversationOverview).mockClear();
      window.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "o",
          ctrlKey: true,
          altKey: true,
          bubbles: true,
        }),
      );
      await Promise.resolve();
      expect(client.getConversationOverview).toHaveBeenCalledWith("conv-1");
    } finally {
      unmount();
    }
  });

  it("loads installed skills at startup and autocompletes skills/commands on / at start or mid-prompt", async () => {
    const root = document.createElement("div");
    const { client } = createMockClient();
    client.getCustomizations = vi.fn().mockResolvedValue({
      rules: [],
      skills: [
        {
          name: "anim",
          description: "Focused MLBB Animation-Only Orchestrator (/anim).",
          scope: "global",
          estimated_tokens: 420,
          excluded: false,
        },
        {
          name: "animated-new",
          description: "Create high-impact, context-aware game mod animations.",
          scope: "global",
          estimated_tokens: 800,
          excluded: false,
        },
        {
          name: "huge-skill",
          description: "Large skill excluded from passive prompt summary.",
          scope: "plugin:mlbb",
          estimated_tokens: 18000,
          excluded: true,
        },
      ],
      mcp_servers: [],
      plugins: [],
    });

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();
      expect(client.getCustomizations).toHaveBeenCalledWith(false, "proj-1");

      const input = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      input.focus();

      // 1. Typing `/` alone lists Antigravity commands + installed skills
      input.value = "/";
      input.setSelectionRange(1, 1);
      input.dispatchEvent(new Event("input", { bubbles: true }));

      let popText = root.querySelector(".rg-popover")?.textContent || "";
      expect(popText).toContain("btw");
      expect(popText).toContain("goal");
      expect(popText).toContain("grill-me");
      expect(popText).toContain("teamwork");
      expect(popText).toContain("learn");
      expect(popText).toContain("boost");
      expect(popText).toContain("anim");
      expect(popText).toContain("animated-new");
      expect(popText).toContain("huge-skill");

      // 2. Typing `/` mid-prompt filters cleanly and replaces ONLY the `/query` token
      const prefix = "tolong buatkan skin ling pake ";
      input.value = `${prefix}/ani`;
      input.setSelectionRange(input.value.length, input.value.length);
      input.dispatchEvent(new Event("input", { bubbles: true }));

      const items = Array.from(
        root.querySelectorAll<HTMLButtonElement>(
          ".rg-popover [data-action='pick-slash']",
        ),
      );
      expect(items.map((el) => el.getAttribute("data-slash-cmd"))).toEqual([
        "/anim",
        "/animated-new",
      ]);

      // ArrowDown selects `/animated-new`, Tab inserts `/animated-new ` after prefix
      window.dispatchEvent(
        new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }),
      );
      const selected = root.querySelector(
        ".rg-popover-item.is-selected",
      ) as HTMLElement | null;
      expect(selected?.getAttribute("data-slash-cmd")).toBe("/animated-new");

      window.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Tab", bubbles: true }),
      );
      const updatedInput =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      expect(updatedInput.value).toBe(`${prefix}/animated-new `);
      expect(document.activeElement).toBe(updatedInput);
      expect(root.querySelector(".rg-popover")).toBeNull();

      // 3. Clicking + -> Actions preserves existing draft and opens slash menu with skills
      updatedInput.value = "coba cek ";
      updatedInput.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='toggle-context-menu']")!
        .click();
      root
        .querySelector<HTMLButtonElement>("[data-action='context-add-actions']")!
        .click();

      const afterActionsInput =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      expect(afterActionsInput.value).toBe("coba cek /");
      expect(root.querySelector(".rg-popover")?.textContent).toContain("anim");

      // Click a skill row directly -> keeps prefix `"coba cek "` and replaces `/` with `/anim `
      root
        .querySelector<HTMLButtonElement>(
          ".rg-popover [data-action='pick-slash'][data-slash-cmd='/anim']",
        )!
        .click();
      const finalInput =
        root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      expect(finalInput.value).toBe("coba cek /anim ");
      expect(root.querySelector(".rg-popover")).toBeNull();

      // 4. Typing `/usage` + Enter still runs `/usage` directly instead of requiring two Enters
      finalInput.focus();
      finalInput.value = "/usage";
      finalInput.setSelectionRange(6, 6);
      finalInput.dispatchEvent(new Event("input", { bubbles: true }));
      window.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
      );
      await Promise.resolve();
      await Promise.resolve();
      expect(client.getUsage).toHaveBeenCalled();
    } finally {
      unmount();
    }
  });

  it("sorts projects and conversations by newest activity at top and preserves sidebar scroll on click", async () => {
    const root = document.createElement("div");
    const { client } = createMockClient();
    const now = Date.now();

    const boot = await client.getBootstrapState();
    vi.mocked(client.getBootstrapState).mockResolvedValue({
      ...boot,
      projects: [
        {
          id: "proj-stale",
          name: "Stale Project",
          path: "/tmp/stale",
          created_at_ms: now - 10_000,
        },
        {
          id: "proj-old-created-newest-chat",
          name: "Active Project",
          path: "/tmp/active",
          created_at_ms: now - 500_000,
        },
        {
          id: "proj-empty-older",
          name: "Empty Older",
          path: "/tmp/empty",
          created_at_ms: now - 300_000,
        },
      ],
      conversations: [
        {
          local_id: "conv-stale",
          agy_conversation_id: null,
          project_id: "proj-stale",
          title: "Old Stale Chat",
          pinned: false,
          created_at_ms: now - 200_000,
          updated_at_ms: now - 150_000,
          model: "gemini-4-carbon-high",
          effort: "high",
          mode: "request-review",
          last_usage: null,
        },
        {
          local_id: "conv-active-older",
          agy_conversation_id: null,
          project_id: "proj-old-created-newest-chat",
          title: "Earlier Active Chat",
          pinned: false,
          created_at_ms: now - 80_000,
          updated_at_ms: now - 60_000,
          model: "gemini-4-carbon-high",
          effort: "high",
          mode: "request-review",
          last_usage: null,
        },
        {
          local_id: "conv-active-newest",
          agy_conversation_id: null,
          project_id: "proj-old-created-newest-chat",
          title: "Latest Active Chat",
          pinned: false,
          created_at_ms: now - 5_000,
          updated_at_ms: now - 2_000,
          model: "gemini-4-carbon-high",
          effort: "high",
          mode: "request-review",
          last_usage: null,
        },
      ],
    });

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      const projNames = Array.from(
        root.querySelectorAll<HTMLElement>(".rg-project-group .rg-project-label span"),
      ).map((el) => el.textContent?.trim());
      // Active Project has the newest conversation (now - 2s), followed by Stale Project (now - 10s created / -150s chat), then Empty Older
      expect(projNames).toEqual([
        "Active Project",
        "Stale Project",
        "Empty Older",
      ]);

      const activeConvs = Array.from(
        root
          .querySelectorAll(".rg-project-group")[0]!
          .querySelectorAll<HTMLElement>(".rg-conv-item"),
      ).map((el) => el.getAttribute("data-conv-id"));
      expect(activeConvs).toEqual(["conv-active-newest", "conv-active-older"]);

      // Clicking a conversation preserves sidebar scrollTop instead of resetting to 0
      const sbScroll = root.querySelector<HTMLElement>(".rg-sidebar-scroll")!;
      Object.defineProperty(sbScroll, "scrollHeight", {
        value: 900,
        configurable: true,
      });
      Object.defineProperty(sbScroll, "clientHeight", {
        value: 300,
        configurable: true,
      });
      sbScroll.scrollTop = 240;

      root
        .querySelector<HTMLElement>(".rg-conv-item[data-conv-id='conv-stale']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector<HTMLElement>(".rg-sidebar-scroll")!.scrollTop,
      ).toBe(240);
    } finally {
      unmount();
    }
  });

  it("renders file-type icons only for called file paths (e.g. Kotlin, CSS) and file:// links", async () => {
    const root = document.createElement("div");
    const { client } = createMockClient();
    vi.mocked(client.getConversationTranscript).mockResolvedValue({
      local_id: "conv-1",
      turns: [
        {
          turn_id: "turn-icons",
          user_text: "Cek MainActivity.kt",
          created_at_ms: Date.now() - 10_000,
          usage: null,
          denied_actions: [],
          steps: [
            {
              step_index: 1,
              kind: "tool",
              status: "done",
              tool_name: "read_file",
              tool_params_json: JSON.stringify({
                Path: "/app/src/MainActivity.kt",
                StartLine: 1,
                EndLine: 40,
              }),
              tool_output: "class MainActivity {}",
              text: "",
              duration_seconds: 1,
              error_message: null,
            },
            {
              step_index: 2,
              kind: "tool",
              status: "done",
              tool_name: "edit_file",
              tool_params_json: JSON.stringify({
                Path: "/app/src/styles/app.css",
              }),
              tool_output: "updated",
              text: "",
              duration_seconds: 1,
              error_message: null,
            },
            {
              step_index: 3,
              kind: "tool",
              status: "done",
              tool_name: "run_command",
              tool_params_json: JSON.stringify({
                CommandLine: "gradle test",
                toolSummary: "Run gradle tests",
              }),
              tool_output: "ok",
              text: "",
              duration_seconds: 1,
              error_message: null,
            },
            {
              step_index: 4,
              kind: "agent-response",
              status: "done",
              tool_name: null,
              tool_params_json: null,
              tool_output: null,
              text: "Sudah dicek di [MainActivity.kt](file:///app/src/MainActivity.kt) untuk bahasa Kotlin tanpa ikon di teks biasa.",
              duration_seconds: null,
              error_message: null,
            },
          ],
        },
      ],
    });

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector(".rg-step-row .rg-file-icon[data-file-ext='kt'] svg"),
      ).not.toBeNull();
      expect(
        root.querySelector(".rg-step-row .rg-file-icon[data-file-ext='css'] svg"),
      ).not.toBeNull();
      // Non-file command row must NOT render a file icon
      const stepRows = root.querySelectorAll(".rg-step-row");
      expect(stepRows[2]?.querySelector(".rg-file-icon")).toBeNull();

      // Markdown file:// link renders inline file icon, while prose words do not
      const fileLink = root.querySelector(".rg-markdown a[href^='file://']")!;
      expect(fileLink.querySelector(".rg-file-icon[data-file-ext='kt'] svg")).not.toBeNull();
      expect(root.querySelectorAll(".rg-markdown .rg-file-icon").length).toBe(1);
    } finally {
      unmount();
    }
  });

  it("paginates large skill popovers and preserves prior turns/scroll during streaming deltas", async () => {
    const root = document.createElement("div");
    const { client, emit } = createMockClient();

    client.getCustomizations = vi.fn().mockResolvedValue({
      rules: [],
      skills: Array.from({ length: 55 }, (_, i) => ({
        name: `skill-${String(i + 1).padStart(2, "0")}`,
        description: `Description for skill ${i + 1}`,
        scope: "global",
        estimated_tokens: 200,
        excluded: false,
      })),
      mcp_servers: [],
      plugins: [],
    });

    vi.mocked(client.getConversationTranscript).mockResolvedValue({
      local_id: "conv-1",
      turns: [
        {
          turn_id: "turn-1",
          user_text: "First finished turn",
          created_at_ms: Date.now() - 20_000,
          usage: null,
          denied_actions: [],
          steps: [
            {
              step_index: 1,
              kind: "agent-response",
              status: "done",
              tool_name: null,
              tool_params_json: null,
              tool_output: null,
              text: "First reply stays mounted",
              duration_seconds: null,
              error_message: null,
            },
          ],
        },
        {
          turn_id: "turn-2",
          user_text: "Active streaming turn",
          created_at_ms: Date.now() - 5_000,
          usage: null,
          denied_actions: [],
          steps: [],
        },
      ],
    });

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      // 1. Chunked skill popover renders at most 20 rows initially instead of all 67
      const input = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      input.focus();
      input.value = "/";
      input.setSelectionRange(1, 1);
      input.dispatchEvent(new Event("input", { bubbles: true }));

      expect(
        root.querySelectorAll(".rg-popover [data-action='pick-slash']").length,
      ).toBe(20);
      const moreBtn = root.querySelector<HTMLButtonElement>(
        "[data-action='popover-load-more']",
      );
      expect(moreBtn).not.toBeNull();

      // Loading more reveals the next chunk
      moreBtn!.click();
      expect(
        root.querySelectorAll(".rg-popover [data-action='pick-slash']").length,
      ).toBe(40);

      // Typing a filter finds deep skills like skill-52 immediately
      input.value = "/skill-52";
      input.setSelectionRange(9, 9);
      input.dispatchEvent(new Event("input", { bubbles: true }));
      expect(
        Array.from(
          root.querySelectorAll(".rg-popover [data-action='pick-slash']"),
        ).map((b) => b.getAttribute("data-slash-cmd")),
      ).toEqual(["/skill-52"]);

      // 2. Incremental turn patch keeps earlier turn DOM node & scrolled-up scrollTop intact
      const chatScroll = root.querySelector<HTMLElement>("#chat-scroll-container")!;
      Object.defineProperty(chatScroll, "scrollHeight", {
        value: 1500,
        configurable: true,
      });
      Object.defineProperty(chatScroll, "clientHeight", {
        value: 400,
        configurable: true,
      });
      chatScroll.scrollTop = 120;

      const turn1NodeBefore = root.querySelector("article.rg-turn[data-turn-id='turn-1']")!;
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "turn-2",
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "active",
          tool_name: "read_file",
          tool_params_json: JSON.stringify({ Path: "MainActivity.kt" }),
          tool_output: null,
          text: "",
          duration_seconds: null,
          error_message: null,
        },
      });

      const turn1NodeAfter = root.querySelector("article.rg-turn[data-turn-id='turn-1']")!;
      expect(turn1NodeAfter).toBe(turn1NodeBefore);
      expect(
        root.querySelector<HTMLElement>("#chat-scroll-container")!.scrollTop,
      ).toBe(120);
      expect(
        root.querySelector(".rg-turn[data-turn-id='turn-2'] .rg-file-icon[data-file-ext='kt']"),
      ).not.toBeNull();
    } finally {
      unmount();
    }
  });

  it("shows live running state, Antigravity Checklist card, Focus bar, and live IDE poll completion", async () => {
    vi.useFakeTimers();
    const t0 = new Date("2026-12-28T03:00:00Z").getTime();
    vi.setSystemTime(t0);
    let unmount: (() => void) | null = null;

    try {
      const root = document.createElement("div");
      const { client } = createMockClient();
      const boot = await client.getBootstrapState();
      const runningConv = {
        ...boot.conversations[0],
        local_id: "agy-conv-live",
        agy_conversation_id: "conv-live",
        title: "Conversation Progress And UI Feature Request",
        updated_at_ms: t0 - 5_000,
        is_running: true,
      };
      vi.mocked(client.getBootstrapState).mockResolvedValue({
        ...boot,
        conversations: [runningConv],
      });

      const runningTranscript = {
        local_id: "agy-conv-live",
        turns: [
          {
            turn_id: "imported-turn-1",
            user_text: "gas push & release",
            created_at_ms: t0 - 12_000,
            usage: null,
            denied_actions: [],
            steps: [
              {
                step_index: 1,
                kind: "tool" as const,
                status: "done" as const,
                tool_name: "update_steps",
                tool_params_json: JSON.stringify({
                  steps: [
                    { status: "done", title: "Check version and tags" },
                    { status: "in_progress", title: "Bump version and run tests" },
                    { status: "pending", title: "Publish GitHub release" },
                  ],
                }),
                tool_output: null,
                text: "",
                duration_seconds: null,
                error_message: null,
              },
              {
                step_index: 2,
                kind: "tool" as const,
                status: "done" as const,
                tool_name: "update_focus",
                tool_params_json: JSON.stringify({
                  focus: "Running npm build and Vitest suite",
                }),
                tool_output: null,
                text: "",
                duration_seconds: null,
                error_message: null,
              },
              {
                step_index: 3,
                kind: "tool" as const,
                status: "done" as const,
                tool_name: "read_file",
                tool_params_json: JSON.stringify({ Path: "package.json" }),
                tool_output: null,
                text: "",
                duration_seconds: null,
                error_message: null,
              },
            ],
          },
        ],
      };

      vi.mocked(client.getConversationTranscript).mockResolvedValue(runningTranscript);

      const finishedConv = {
        ...runningConv,
        updated_at_ms: t0 + 1_500,
        is_running: false,
      };
      const finishedTranscript = {
        local_id: "agy-conv-live",
        turns: [
          {
            ...runningTranscript.turns[0],
            steps: [
              {
                ...runningTranscript.turns[0].steps[0],
                tool_params_json: JSON.stringify({
                  steps: [
                    { status: "done", title: "Check version and tags" },
                    { status: "done", title: "Bump version and run tests" },
                    { status: "done", title: "Publish GitHub release" },
                  ],
                }),
              },
              runningTranscript.turns[0].steps[2],
              {
                step_index: 4,
                kind: "agent-response" as const,
                status: "done" as const,
                tool_name: null,
                tool_params_json: null,
                tool_output: null,
                text: "Release v0.2.6 sudah publish!",
                duration_seconds: null,
                error_message: null,
              },
            ],
          },
        ],
      };

      client.pollAntigravityLive = vi.fn().mockResolvedValue({
        changed: true,
        conversations: [finishedConv],
        projects: null,
        active_transcript: finishedTranscript,
      });

      document.body.appendChild(root);
      unmount = await mountApp(root, client);
      await Promise.resolve();
      await Promise.resolve();

      // 1. Sidebar displays running spinner even for externally active IDE conversation
      expect(
        root.querySelector(".rg-conv-item[data-conv-id='agy-conv-live'] .rg-conv-running .rg-conv-running-icon"),
      ).not.toBeNull();

      // 2. Checklist card & Live Focus bar render, raw update_steps/focus tool rows hidden, finished footer hidden!
      const checklist = root.querySelector(".rg-checklist-card");
      expect(checklist).not.toBeNull();
      expect(checklist?.textContent).toContain("Check version and tags");
      expect(checklist?.textContent).toContain("Bump version and run tests");
      expect(checklist?.querySelectorAll(".rg-check-step.is-active .rg-conv-running-icon").length).toBe(1);
      expect(root.querySelector("#live-turn-progress-label")?.textContent).toBe(
        "Running npm build and Vitest suite",
      );
      expect(root.textContent).not.toContain("Used update_steps");
      expect(root.textContent).not.toContain("Used update_focus");
      expect(root.querySelector(".rg-turn-footer [data-action='copy-turn']")).toBeNull();
      expect(root.querySelector(".rg-user-msg-row [data-action='copy-turn']")).not.toBeNull();

      // Live elapsed timer ticks for externally active IDE turns too!
      const beforeElapsed = root.querySelector("#live-turn-elapsed")?.textContent;
      expect(beforeElapsed).toBe("12s");

      // 3. Advance poll interval -> IDE finishes -> live poll updates sidebar, checklist, and final response
      vi.setSystemTime(t0 + 2_000);
      await vi.advanceTimersByTimeAsync(2_000);

      expect(client.pollAntigravityLive).toHaveBeenCalled();
      expect(
        root.querySelector(".rg-conv-item[data-conv-id='agy-conv-live'] .rg-conv-running"),
      ).toBeNull();
      expect(root.querySelector(".rg-markdown")?.textContent).toContain(
        "Release v0.2.6 sudah publish!",
      );
      expect(root.querySelector("[data-action='copy-turn']")).not.toBeNull();
    } finally {
      unmount?.();
      vi.useRealTimers();
    }
  });

  it("merges tool and thinking steps with empty planner responses into one unified Worked block without separate Ran commands rows", async () => {
    const root = document.createElement("div");
    const { client } = createMockClient();
    vi.mocked(client.getConversationTranscript).mockResolvedValue({
      local_id: "conv-1",
      turns: [
        {
          turn_id: "turn-unified",
          user_text: "Audit REA codebase",
          created_at_ms: Date.now() - 600_000,
          usage: null,
          denied_actions: [],
          steps: [
            {
              step_index: 1,
              kind: "thinking",
              status: "done",
              text: "Inspecting files",
              tool_name: null,
              tool_params_json: null,
              tool_output: null,
              error_message: null,
              duration_seconds: 120,
            },
            {
              step_index: 2,
              kind: "agent-response",
              status: "done",
              text: "",
              tool_name: null,
              tool_params_json: null,
              tool_output: null,
              error_message: null,
              duration_seconds: null,
            },
            {
              step_index: 3,
              kind: "tool",
              status: "done",
              text: "",
              tool_name: "read_file",
              tool_params_json: JSON.stringify({ Path: "src/main.ts" }),
              tool_output: "ok",
              error_message: null,
              duration_seconds: 180,
            },
            {
              step_index: 4,
              kind: "agent-response",
              status: "done",
              text: "   ",
              tool_name: null,
              tool_params_json: null,
              tool_output: null,
              error_message: null,
              duration_seconds: null,
            },
            {
              step_index: 5,
              kind: "tool",
              status: "done",
              text: "",
              tool_name: "run_command",
              tool_params_json: JSON.stringify({
                CommandLine: "cargo test",
                toolSummary: "Run cargo test",
              }),
              tool_output: "test result: ok",
              error_message: null,
              duration_seconds: 208,
            },
            {
              step_index: 6,
              kind: "agent-response",
              status: "done",
              text: "Audit selesai.",
              tool_name: null,
              tool_params_json: null,
              tool_output: null,
              error_message: null,
              duration_seconds: null,
            },
          ],
        },
      ],
    });

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);
    try {
      await Promise.resolve();
      await Promise.resolve();

      const groups = root.querySelectorAll(".rg-activity-group");
      expect(groups.length).toBe(1);
      const summaryText = groups[0].querySelector(".rg-activity-summary")?.textContent || "";
      expect(summaryText).toContain("Worked for 8m 28s");
      expect(summaryText).not.toContain("Ran commands");
      expect(summaryText).not.toContain("Explored files");
      expect(root.querySelector(".rg-activity-phase")).toBeNull();
      expect(groups[0].querySelectorAll(".rg-step-row").length).toBe(3);
      expect(root.querySelectorAll(".rg-markdown").length).toBe(1);
    } finally {
      unmount();
    }
  });

  it("highlights /skill in blue in composer, copies [skill](slashCommand;skill), renders blue skill pills with tooltip, and opens SKILL.md preview on click", async () => {
    const root = document.createElement("div");
    const { client } = createMockClient();
    client.getCustomizations = vi.fn().mockResolvedValue({
      rules_tokens: 0,
      skills_tokens: 200,
      mcp_tokens: 0,
      token_budget: 20000,
      rules: [],
      plugins: [],
      skills: [
        {
          name: "modv2",
          description: "Automated MLBB Full Conversion Mod Pipeline.",
          scope: "Global",
          estimated_tokens: 120,
          excluded: false,
          path: "/home/mukti/.gemini/config/skills/mod/SKILL.md",
        },
      ],
    });
    client.readSkillPreview = vi.fn().mockResolvedValue({
      path: "/home/mukti/.gemini/config/skills/mod/SKILL.md",
      content: [
        "---",
        "name: modv2",
        "description: Automated MLBB Full Conversion Mod Pipeline.",
        "---",
        "",
        "# MLBB Full Conversion Mod Pipeline",
        "",
        "Jalankan workflow ini secara otomatis.",
      ].join("\n"),
      truncated: false,
      size_bytes: 210,
    });

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);
    try {
      await Promise.resolve();
      await Promise.resolve();
      await Promise.resolve();

      const input = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      input.focus();
      input.value = "/modv2 /goal ubah model ling";
      input.setSelectionRange(0, input.value.length);
      input.dispatchEvent(new Event("input", { bubbles: true }));

      // 1. Composer highlight backdrop turns /modv2 and /goal blue
      const blueMarks = root.querySelectorAll(
        "#composer-highlight-backdrop .rg-composer-slash-token",
      );
      expect(blueMarks.length).toBe(2);
      expect(blueMarks[0].textContent).toBe("/modv2");
      expect(blueMarks[1].textContent).toBe("/goal");

      // 2. Copying from composer serializes to [modv2](slashCommand;modv2) [/goal](slashCommand;goal)
      let copiedPlain = "";
      const copyEv = new Event("copy", { bubbles: true, cancelable: true }) as ClipboardEvent;
      Object.defineProperty(copyEv, "clipboardData", {
        value: {
          setData: (_type: string, val: string) => {
            copiedPlain = val;
          },
        },
      });
      input.dispatchEvent(copyEv);
      expect(copyEv.defaultPrevented).toBe(true);
      expect(copiedPlain).toBe(
        "[modv2](slashCommand;modv2) [/goal](slashCommand;goal) ubah model ling",
      );

      // 3. Sending a prompt containing [modv2](slashCommand;modv2) normalizes CLI prompt to /modv2 while rendering blue interactive pills in chat
      input.value =
        "[modv2](slashCommand;modv2) [/goal](slashCommand;goal) ubah model ling";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      root.querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!.click();
      await Promise.resolve();
      await Promise.resolve();

      expect(client.sendChatMessage).toHaveBeenCalledWith(
        "conv-1",
        "/modv2 /goal ubah model ling",
      );

      const pills = root.querySelectorAll<HTMLElement>(".rg-user-msg .rg-slash-pill");
      expect(pills.length).toBe(2);
      expect(pills[0].textContent).toContain("modv2");
      expect(pills[0].getAttribute("data-tooltip")).toContain(
        "Automated MLBB Full Conversion Mod Pipeline.",
      );
      expect(pills[1].textContent).toContain("/goal");

      // 4. Clicking the skill pill opens SKILL.md in Right Side Panel with breadcrumb, frontmatter metadata, and rendered Markdown
      pills[0].click();
      await Promise.resolve();
      await Promise.resolve();

      expect(client.readSkillPreview).toHaveBeenCalledWith("modv2", "proj-1");
      const drawer = root.querySelector(".rg-drawer");
      expect(drawer).not.toBeNull();
      expect(drawer?.textContent).toContain("SKILL.md");
      expect(drawer?.textContent).toContain("modv2");
      expect(drawer?.textContent).toContain(
        "MLBB Full Conversion Mod Pipeline",
      );
      expect(drawer?.textContent).toContain("Jalankan workflow ini secara otomatis.");
    } finally {
      unmount();
    }
  });

  it("scrolls straight to bottom on conversation open (even when previous chat was scrolled to top and target was hover-prefetched) and follows thinking/tool streaming at bottom", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    const root = document.createElement("div");
    const { client, emit } = createMockClient();
    const boot = await client.getBootstrapState();
    const conv2 = {
      ...boot.conversations[0],
      local_id: "conv-2",
      agy_conversation_id: "agy-conv-2",
      title: "Second Long Conversation",
      pinned: false,
      updated_at_ms: Date.now() - 30_000,
    };
    vi.mocked(client.getBootstrapState).mockResolvedValue({
      ...boot,
      conversations: [boot.conversations[0], conv2],
    });
    vi.mocked(client.getConversationTranscript).mockImplementation(async (lid) => ({
      local_id: lid,
      turns: [
        {
          turn_id: `${lid}-t1`,
          user_text: "Long history prompt",
          created_at_ms: Date.now() - 60_000,
          usage: null,
          denied_actions: [],
          steps: [
            {
              step_index: 1,
              kind: "agent-response",
              status: "done",
              text: "Long history reply",
              tool_name: null,
              tool_params_json: null,
              tool_output: null,
              error_message: null,
              duration_seconds: 2,
            },
          ],
        },
      ],
    }));

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);
    try {
      await Promise.resolve();
      await Promise.resolve();

      // Simulate conv-1 scrolled all the way up to top (scrollTop = 0 out of 2400)
      const scroller1 = root.querySelector<HTMLElement>("#chat-scroll-container")!;
      Object.defineProperty(scroller1, "scrollHeight", {
        value: 2400,
        configurable: true,
      });
      Object.defineProperty(scroller1, "clientHeight", {
        value: 400,
        configurable: true,
      });
      scroller1.scrollTop = 0;

      // Hover conv-2 in sidebar first so its transcript is already cached before clicking
      const conv2Btn = root.querySelector<HTMLElement>(
        ".rg-conv-item[data-conv-id='conv-2']",
      )!;
      conv2Btn.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      await Promise.resolve();
      await Promise.resolve();

      // Intercept scrollTop writes when conv-2 mounts so we verify it scrolls to scrollHeight (bottom), NOT 0!
      let lastAssignedScrollTop = -1;
      const origDesc = Object.getOwnPropertyDescriptor(Element.prototype, "scrollTop");
      Object.defineProperty(HTMLElement.prototype, "scrollHeight", {
        configurable: true,
        get() {
          return this.id === "chat-scroll-container" ? 3200 : 100;
        },
      });
      Object.defineProperty(HTMLElement.prototype, "clientHeight", {
        configurable: true,
        get() {
          return this.id === "chat-scroll-container" ? 400 : 50;
        },
      });
      Object.defineProperty(HTMLElement.prototype, "scrollTop", {
        configurable: true,
        get() {
          return (this as unknown as { __st?: number }).__st ?? 0;
        },
        set(v: number) {
          (this as unknown as { __st?: number }).__st = v;
          if (this.id === "chat-scroll-container") {
            lastAssignedScrollTop = v;
          }
        },
      });

      try {
        conv2Btn.click();
        await Promise.resolve();
        await Promise.resolve();

        const scroller2 = root.querySelector<HTMLElement>("#chat-scroll-container")!;
        expect(scroller2.scrollTop).toBe(3200);
        expect(lastAssignedScrollTop).toBe(3200);

        // Now start a live turn on conv-2 where scrollHeight grows during thinking deltas (from 3200 -> 3900)
        let dynamicHeight = 3200;
        Object.defineProperty(HTMLElement.prototype, "scrollHeight", {
          configurable: true,
          get() {
            return this.id === "chat-scroll-container" ? dynamicHeight : 100;
          },
        });
        scroller2.scrollTop = 2800; // pinned at bottom (3200 - 2800 - 400 === 0)

        emit({
          type: "turn_started",
          local_id: "conv-2",
          turn_id: "live-t2",
          pid: 555,
        });
        dynamicHeight = 3600;
        emit({
          type: "step_delta",
          local_id: "conv-2",
          turn_id: "live-t2",
          delta: "Line 1\nLine 2\n",
          step: {
            step_index: 1,
            kind: "thinking",
            status: "active",
            text: "Line 1\nLine 2\n",
            tool_name: null,
            tool_params_json: null,
            tool_output: null,
            error_message: null,
            duration_seconds: null,
          },
        });

        // Second thinking delta expands height by +500px while in-place batcher flushes; must stay pinned to bottom!
        dynamicHeight = 4100;
        emit({
          type: "step_delta",
          local_id: "conv-2",
          turn_id: "live-t2",
          delta: "Many more lines of thoughts...",
          step: {
            step_index: 1,
            kind: "thinking",
            status: "active",
            text: "Line 1\nLine 2\nMany more lines of thoughts...",
            tool_name: null,
            tool_params_json: null,
            tool_output: null,
            error_message: null,
            duration_seconds: null,
          },
        });

        const liveScroller = root.querySelector<HTMLElement>("#chat-scroll-container")!;
        expect(liveScroller.scrollTop).toBe(4100);
      } finally {
        delete (HTMLElement.prototype as unknown as Record<string, unknown>).scrollHeight;
        delete (HTMLElement.prototype as unknown as Record<string, unknown>).clientHeight;
        if (origDesc) {
          Object.defineProperty(Element.prototype, "scrollTop", origDesc);
        } else {
          delete (HTMLElement.prototype as unknown as Record<string, unknown>).scrollTop;
        }
      }
    } finally {
      unmount();
      vi.unstubAllGlobals();
    }
  });

  it("preserves multiline composer height across re-renders, focuses textarea when clicking composer box padding, and renders Error card above composer with Copy log left of Retry", async () => {
    const root = document.createElement("div");
    const { client, emit } = createMockClient();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    client.undoConversationTurn = vi.fn().mockResolvedValue({
      transcript: { local_id: "conv-1", turns: [] },
      restored_prompt: "Deploy build ke server",
    });

    document.body.appendChild(root);
    const unmount = await mountApp(root, client);
    try {
      await Promise.resolve();
      await Promise.resolve();

      // 1. Clicking empty space inside .rg-composer-box (or .rg-composer-controls gap) focuses #composer-input
      const settingsTrigger = root.querySelector<HTMLButtonElement>(
        ".rg-settings-trigger",
      )!;
      settingsTrigger.focus();
      expect(document.activeElement).not.toBe(
        root.querySelector("#composer-input"),
      );

      const composerBox = root.querySelector<HTMLElement>(".rg-composer-box")!;
      composerBox.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      expect(document.activeElement).toBe(
        root.querySelector("#composer-input"),
      );

      // 2. Multiline draft keeps its measured height across menu/settings re-renders and resets scrollTop=0 when <=170px
      const origTaScrollHeight = Object.getOwnPropertyDescriptor(
        HTMLTextAreaElement.prototype,
        "scrollHeight",
      );
      Object.defineProperty(HTMLTextAreaElement.prototype, "scrollHeight", {
        configurable: true,
        get() {
          return this.value.includes("\n") ? 98 : 26;
        },
      });

      try {
        const ta1 = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
        ta1.value = "Baris pertama\nBaris kedua\nBaris ketiga";
        ta1.scrollTop = 44; // simulate WebKitGTK hidden top lines after 1-row collapse
        ta1.dispatchEvent(new Event("input", { bubbles: true }));
        expect(ta1.style.height).toBe("98px");
        expect(ta1.scrollTop).toBe(0);

        // Open and close mode menu (calls refreshComposerMenusOnly) + full shell re-render via sidebar collapse
        root
          .querySelector<HTMLButtonElement>("#composer-mode-trigger")!
          .click();
        root
          .querySelector<HTMLButtonElement>("#composer-mode-trigger")!
          .click();
        const taAfterMenu =
          root.querySelector<HTMLTextAreaElement>("#composer-input")!;
        expect(taAfterMenu.style.height).toBe("98px");

        window.dispatchEvent(
          new KeyboardEvent("keydown", { key: "b", ctrlKey: true }),
        );
        const taAfterShell =
          root.querySelector<HTMLTextAreaElement>("#composer-input")!;
        expect(taAfterShell.style.height).toBe("98px");
      } finally {
        if (origTaScrollHeight) {
          Object.defineProperty(
            HTMLTextAreaElement.prototype,
            "scrollHeight",
            origTaScrollHeight,
          );
        } else {
          delete (
            HTMLTextAreaElement.prototype as unknown as Record<string, unknown>
          ).scrollHeight;
        }
      }

      // 3. Mid-turn AI failure shows Error card directly above .rg-composer-box with ! icon, error log, and [Copy log] [Retry]
      const taSend = root.querySelector<HTMLTextAreaElement>("#composer-input")!;
      taSend.value = "Deploy build ke server";
      taSend.dispatchEvent(new Event("input", { bubbles: true }));
      root
        .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")!
        .click();
      await Promise.resolve();
      await Promise.resolve();

      emit({
        type: "turn_started",
        local_id: "conv-1",
        turn_id: "turn-1",
        pid: 777,
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "turn-1",
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "error",
          text: "",
          tool_name: "run_command",
          tool_params_json: JSON.stringify({ CommandLine: "deploy.sh" }),
          tool_output: "Connecting to production...",
          error_message: "stream terminated: 503 upstream unavailable",
          duration_seconds: 1.2,
        },
      });
      emit({
        type: "turn_finished",
        local_id: "conv-1",
        turn_id: "turn-1",
        status: "ERROR",
        usage: null,
        denied_actions: [],
        error: "agy stream aborted: 503 upstream unavailable",
      });
      await Promise.resolve();

      const errorCard = root.querySelector<HTMLElement>(
        "#composer-slot .rg-composer-error-card",
      );
      expect(errorCard).not.toBeNull();
      expect(root.querySelector("#chat-scroll-container .rg-composer-error-card")).toBeNull();
      expect(errorCard?.querySelector(".rg-composer-error-icon")).not.toBeNull();
      expect(errorCard?.textContent).toContain(
        "agy stream aborted: 503 upstream unavailable",
      );

      // Verify button order at bottom-right: Copy log on the LEFT, Retry on the RIGHT
      const actionBtns = Array.from(
        errorCard!.querySelectorAll<HTMLButtonElement>(
          ".rg-composer-error-actions button",
        ),
      );
      expect(actionBtns.map((b) => b.getAttribute("data-action"))).toEqual([
        "copy-error-log",
        "retry-failed-turn",
      ]);

      // Clicking Copy log copies the full error log
      actionBtns[0].click();
      await Promise.resolve();
      expect(writeText).toHaveBeenCalledTimes(1);
      expect(writeText.mock.calls[0][0]).toContain(
        "agy stream aborted: 503 upstream unavailable",
      );

      // Clicking Retry clears the error card, cleans up failed turn, and re-sends the prompt
      vi.mocked(client.sendChatMessage).mockClear();
      vi.mocked(client.sendChatMessage).mockResolvedValue("turn-retry-2");
      actionBtns[1].click();
      await Promise.resolve();
      await Promise.resolve();
      await Promise.resolve();

      expect(
        root.querySelector("#composer-slot .rg-composer-error-card"),
      ).toBeNull();
      expect(client.sendChatMessage).toHaveBeenCalledWith(
        "conv-1",
        "Deploy build ke server",
      );
    } finally {
      unmount();
    }
  });

  it("opens file:// links, step files, media with video codec fallback, and embedded Web preview with modal auto-hide in Right Side Panel", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const { client, emit } = createMockClient();

    client.openLocalPathViewer = vi.fn().mockImplementation(async (_projId, target) => {
      if (target.includes("demo.mp4")) {
        return {
          path: "/tmp/demo.mp4",
          display_name: "demo.mp4",
          kind: "video",
          content: "",
          media_url: "http://rgmedia.localhost/tok1/demo.mp4",
          mime_type: "video/mp4",
          size_bytes: 2048,
          truncated: false,
          start_line: null,
          end_line: null,
          project_rel_path: null,
        };
      }
      if (target.includes("notes.md")) {
        return {
          path: "/repo/notes.md",
          display_name: "notes.md",
          kind: "markdown",
          content: "# Spec Title\n\nBody paragraph.",
          media_url: null,
          mime_type: "text/markdown",
          size_bytes: 32,
          truncated: false,
          start_line: null,
          end_line: null,
          project_rel_path: "notes.md",
        };
      }
      return {
        path: "/repo/src/lib.rs",
        display_name: "lib.rs",
        kind: "code",
        content: "line1\nline2\nline3\nline4\nline5",
        media_url: null,
        mime_type: "text/x-rust",
        size_bytes: 29,
        truncated: false,
        start_line: 2,
        end_line: 4,
        project_rel_path: "src/lib.rs",
      };
    });
    client.openLocalPathExternally = vi.fn().mockResolvedValue(undefined);
    client.openWebPreview = vi.fn().mockImplementation(async (url) => url);
    client.updateWebPreviewBounds = vi.fn().mockResolvedValue(undefined);
    client.setWebPreviewVisible = vi.fn().mockResolvedValue(undefined);
    client.webPreviewControl = vi.fn().mockResolvedValue(undefined);

    const unmount = await mountApp(root, client);
    try {
      emit({
        type: "turn_started",
        local_id: "conv-1",
        turn_id: "t-v",
        pid: 12,
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-v",
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "done",
          text: "",
          tool_name: "read_file",
          tool_params_json: JSON.stringify({
            Path: "/repo/src/lib.rs",
            StartLine: 2,
            EndLine: 4,
          }),
          tool_output: null,
          error_message: null,
          duration_seconds: 0.2,
        },
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-v",
        delta: null,
        step: {
          step_index: 2,
          kind: "agent-response",
          status: "done",
          text: "Inspect [notes](file:///repo/notes.md), [video](file:///tmp/demo.mp4), and [Antigravity](https://antigravity.google).",
          tool_name: null,
          tool_params_json: null,
          tool_output: null,
          error_message: null,
          duration_seconds: 0.2,
        },
      });

      // 1. Clicking step filename opens code viewer with highlighted #L2-4 lines
      root.querySelector<HTMLButtonElement>(".rg-step-file-btn")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(client.openLocalPathViewer).toHaveBeenCalledWith("proj-1", "/repo/src/lib.rs#L2-4");
      expect(root.querySelectorAll(".rg-code-line.is-highlighted")).toHaveLength(3);

      // 2. Clicking file:// markdown link opens rendered Markdown viewer & allows Preview/Raw toggle
      const mdLink = Array.from(root.querySelectorAll<HTMLAnchorElement>(".rg-markdown a")).find(
        (a) => a.getAttribute("href") === "file:///repo/notes.md",
      )!;
      mdLink.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      await Promise.resolve();
      await Promise.resolve();
      expect(root.querySelector(".rg-viewer-scroll .rg-markdown h1")?.textContent).toBe("Spec Title");
      root.querySelector<HTMLButtonElement>("[data-action='set-viewer-raw'][data-viewer-raw='true']")!.click();
      expect(root.querySelector(".rg-code-viewer")?.textContent).toContain("# Spec Title");

      // 3. Back button navigates history to /repo/src/lib.rs
      root.querySelector<HTMLButtonElement>("[data-action='viewer-nav-back']")!.click();
      expect(root.querySelector(".rg-viewer-toolbar")?.textContent).toContain("lib.rs#L2-4");

      // 4. Clicking file:// video shows video tag and unhides codec fallback on decode error
      const vidLink = Array.from(root.querySelectorAll<HTMLAnchorElement>(".rg-markdown a")).find(
        (a) => a.getAttribute("href") === "file:///tmp/demo.mp4",
      )!;
      vidLink.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      await Promise.resolve();
      await Promise.resolve();
      const vidEl = root.querySelector<HTMLVideoElement>("#right-viewer-video")!;
      expect(vidEl).not.toBeNull();
      vidEl.dispatchEvent(new Event("error"));
      const fallback = root.querySelector<HTMLElement>("#right-viewer-codec-fallback")!;
      expect(fallback.hidden).toBe(false);
      root.querySelector<HTMLButtonElement>("#right-viewer-codec-fallback [data-action='open-viewer-external']")!.click();
      expect(client.openLocalPathExternally).toHaveBeenCalledWith("proj-1", "/tmp/demo.mp4");

      // 5. Clicking https:// opens embedded Web tab & opening Settings hides native child WebView
      const webLink = Array.from(root.querySelectorAll<HTMLAnchorElement>(".rg-markdown a")).find(
        (a) => a.getAttribute("href") === "https://antigravity.google",
      )!;
      webLink.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      await Promise.resolve();
      await Promise.resolve();
      expect(client.openWebPreview).toHaveBeenCalled();
      expect(root.querySelector("#right-web-stage")).not.toBeNull();

      root.querySelector<HTMLButtonElement>("[data-action='open-settings']")!.click();
      expect(client.setWebPreviewVisible).toHaveBeenCalledWith(false);
    } finally {
      unmount();
      root.remove();
      vi.unstubAllGlobals();
    }
  });

  it("supports Git stage/diff coloring, Ctrl+P Quick Open, Ctrl+F Chat Find, Skill/MCP/Updates Settings, multitask background spinner, immediate Stop, and stall indicator", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const { client, emit } = createMockClient();
    const baseBoot = await client.getBootstrapState();
    baseBoot.conversations.push({
      local_id: "conv-2",
      agy_conversation_id: "agy-conv-2",
      project_id: "proj-1",
      title: "Second Concurrent Task",
      pinned: false,
      created_at_ms: Date.now() - 1000,
      updated_at_ms: Date.now() - 500,
      model: "gemini-4-carbon-high",
      effort: "high",
      mode: "request-review",
      last_usage: null,
    });
    vi.mocked(client.getBootstrapState).mockResolvedValue(baseBoot);
    vi.mocked(client.getProjectGitDiff).mockResolvedValue({
      files: [{ status: " M", path: "README.md" }],
      diff_text: "diff --git a/README.md b/README.md\n@@ -1 +1 @@\n-Old line\n+New line",
      is_git_repo: true,
    });
    client.gitFileAction = vi.fn().mockResolvedValue({
      files: [{ status: "M ", path: "README.md" }],
      diff_text: "+New line",
      is_git_repo: true,
    });
    client.getCustomizations = vi.fn().mockResolvedValue({
      rules_tokens: 100,
      skills_tokens: 200,
      mcp_tokens: 50,
      token_budget: 20000,
      rules: [],
      plugins: [],
      workflows: [],
      mcp_servers: [],
      skills: [],
      agents: [],
    });
    client.createUserSkill = vi.fn().mockResolvedValue({
      rules_tokens: 100,
      skills_tokens: 250,
      mcp_tokens: 50,
      token_budget: 20000,
      rules: [],
      plugins: [],
      workflows: [],
      mcp_servers: [],
      skills: [
        {
          name: "my-custom-skill",
          description: "Custom test skill",
          scope: "User",
          estimated_tokens: 50,
          excluded: false,
          path: "/home/u/.gemini/config/skills/my-custom-skill/SKILL.md",
        },
      ],
      agents: [],
    });
    client.manageAgyMcp = vi.fn().mockResolvedValue({
      rules_tokens: 100,
      skills_tokens: 250,
      mcp_tokens: 80,
      token_budget: 20000,
      rules: [],
      plugins: [],
      workflows: [],
      mcp_servers: [
        {
          name: "docs-mcp",
          transport: "http",
          target: "https://mcp.example.com",
          args: [],
          enabled: true,
          source: "CLI",
          config_path: "",
        },
      ],
      skills: [],
      agents: [],
    });
    client.checkAntigravityUpdates = vi.fn().mockResolvedValue({
      agy_found: true,
      agy_version: "1.6.1",
      agy_path: "/usr/bin/agy",
      agy_update_message: "Up to date",
      agy_update_available: false,
      server_running: true,
      server_version: "1.6.1",
      server_needs_restart: false,
      rustgravity_current: "0.3.3",
      rustgravity_latest: "0.3.3",
      rustgravity_update_available: false,
      rustgravity_release_url: null,
      install_hint: "",
    });
    client.openLocalPathViewer = vi.fn().mockResolvedValue({
      path: "/home/mukti/Projects/MuktOS/src/main.rs",
      display_name: "main.rs",
      kind: "code",
      content: "fn main() {}",
      media_url: null,
      mime_type: "text/x-rust",
      size_bytes: 12,
      truncated: false,
      start_line: null,
      end_line: null,
      project_rel_path: "src/main.rs",
    });

    const unmount = await mountApp(root, client);
    try {
      // 1. Review tab renders colored diff and stages file
      root.querySelector<HTMLButtonElement>("[data-action='toggle-diff-drawer']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(root.querySelector(".rg-diff-line.is-add")?.textContent).toContain("+New line");
      expect(root.querySelector(".rg-diff-line.is-del")?.textContent).toContain("-Old line");
      root.querySelector<HTMLButtonElement>("[data-action='git-stage-file'][data-file-path='README.md']")!.click();
      await Promise.resolve();
      expect(client.gitFileAction).toHaveBeenCalledWith("proj-1", "stage", "README.md", null);

      // 2. Ctrl+P opens Quick Open and picking a file opens it in Viewer
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "p", ctrlKey: true, bubbles: true }));
      await Promise.resolve();
      await Promise.resolve();
      const qoInp = root.querySelector<HTMLInputElement>("#quick-open-input")!;
      expect(qoInp).not.toBeNull();
      qoInp.value = "main.rs";
      qoInp.dispatchEvent(new Event("input", { bubbles: true }));
      root.querySelector<HTMLButtonElement>("[data-action='quick-open-pick'][data-file-path='src/main.rs']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(client.openLocalPathViewer).toHaveBeenCalledWith("proj-1", "src/main.rs");

      // 3. Ctrl+F finds matching turn in active conversation
      emit({ type: "turn_started", local_id: "conv-1", turn_id: "t-find", pid: 44 });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-find",
        delta: "Benchmark needle found here",
        step: {
          step_index: 1,
          kind: "agent-response",
          status: "done",
          text: "Benchmark needle found here",
          tool_name: null,
          tool_params_json: null,
          tool_output: null,
          error_message: null,
          duration_seconds: 0.1,
        },
      });
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, bubbles: true }));
      const findInp = root.querySelector<HTMLInputElement>("#chat-find-input")!;
      findInp.value = "needle";
      findInp.dispatchEvent(new Event("input", { bubbles: true }));
      expect(root.querySelector(".rg-chat-search-count")?.textContent).toBe("1 / 1");
      expect(root.querySelector(".is-search-active-match")).not.toBeNull();

      // 4. Switch to conv-2 while conv-1 is active/running -> conv-1 stays spinning in sidebar, heartbeat stall flags amber, and Stop clears immediately
      root.querySelector<HTMLElement>("[data-action='select-conv'][data-conv-id='conv-2']")!.click();
      await Promise.resolve();
      const conv1RowSpinning = root.querySelector<HTMLElement>(".rg-conv-item[data-conv-id='conv-1']");
      expect(conv1RowSpinning?.querySelector(".rg-conv-running")).not.toBeNull();

      emit({
        type: "turn_heartbeat",
        local_id: "conv-1",
        turn_id: "t-find",
        idle_seconds: 75,
        is_stalled: true,
      });
      const conv1RowStalled = root.querySelector<HTMLElement>(".rg-conv-item[data-conv-id='conv-1']");
      expect(conv1RowStalled?.classList.contains("is-stalled")).toBe(true);
      expect(conv1RowStalled?.querySelector(".rg-conv-stalled")).not.toBeNull();

      // Switch back to conv-1 -> sees stalled progress bar + Stop button clears spinner immediately
      root.querySelector<HTMLElement>("[data-action='select-conv'][data-conv-id='conv-1']")!.click();
      await Promise.resolve();
      const stalledBar = root.querySelector<HTMLElement>("#live-turn-progress-bar.is-stalled");
      expect(stalledBar?.textContent).toContain("may be stalled");
      stalledBar!.querySelector<HTMLButtonElement>("[data-action='stop-stalled-conv']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(client.stopChatGeneration).toHaveBeenCalledWith("conv-1");
      expect(root.querySelector("#live-turn-progress-bar")).toBeNull();

      // 5. Settings Skill Create, MCP Add, and Antigravity Update Checker
      root.querySelector<HTMLButtonElement>("[data-action='open-settings']")!.click();
      root.querySelector<HTMLButtonElement>("[data-settings-tab='conversations']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      root.querySelector<HTMLButtonElement>("[data-action='toggle-skill-create']")!.click();
      root.querySelector<HTMLInputElement>("#skill-create-name")!.value = "my-custom-skill";
      root.querySelector<HTMLInputElement>("#skill-create-desc")!.value = "Custom test skill";
      root.querySelector<HTMLTextAreaElement>("#skill-create-body")!.value = "# Body";
      root.querySelector<HTMLButtonElement>("[data-action='submit-create-skill']")!.click();
      await Promise.resolve();
      expect(client.createUserSkill).toHaveBeenCalledWith("my-custom-skill", "Custom test skill", "# Body");

      root.querySelector<HTMLInputElement>("#mcp-add-name")!.value = "docs-mcp";
      root.querySelector<HTMLSelectElement>("#mcp-add-transport")!.value = "http";
      root.querySelector<HTMLInputElement>("#mcp-add-target")!.value = "https://mcp.example.com";
      root.querySelector<HTMLButtonElement>("[data-action='mcp-manage'][data-mcp-op='add']")!.click();
      await Promise.resolve();
      expect(client.manageAgyMcp).toHaveBeenCalledWith("add", {
        name: "docs-mcp",
        transport: "http",
        target: "https://mcp.example.com",
        args: [],
      });

      root.querySelector<HTMLButtonElement>("[data-settings-tab='application']")!.click();
      root.querySelector<HTMLButtonElement>("[data-action='check-agy-updates']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(client.checkAntigravityUpdates).toHaveBeenCalled();
      expect(root.querySelector("#settings-modal-body")?.textContent).toContain("v1.6.1");
    } finally {
      unmount();
      root.remove();
      vi.unstubAllGlobals();
    }
  });

  it("handles staged vs unstaged git actions, Global skill deletion, conversation_updated DOM preservation, and project-scoped skill preview", async () => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client, emit } = createMockClient();

    vi.mocked(client.getProjectGitDiff).mockResolvedValue({
      is_git_repo: true,
      diff_text: "diff --git a/staged.ts b/staged.ts\n+ok\n",
      files: [
        { path: "staged.ts", status: "M " },
        { path: "unstaged.ts", status: " M" },
      ],
    });
    client.getCustomizations = vi.fn().mockResolvedValue({
      rules_tokens: 10,
      skills_tokens: 20,
      mcp_tokens: 0,
      token_budget: 20000,
      rules: [],
      plugins: [],
      workflows: [],
      mcp_servers: [],
      skills: [
        {
          name: "user-global-skill",
          description: "Global skill",
          scope: "Global",
          estimated_tokens: 10,
          excluded: false,
          path: "/home/u/.gemini/config/skills/user-global-skill/SKILL.md",
        },
        {
          name: "plugin-skill",
          description: "Plugin skill",
          scope: "Plugins",
          estimated_tokens: 10,
          excluded: false,
          path: "/home/u/.gemini/plugins/cache/plugin-skill/SKILL.md",
        },
      ],
      agents: [],
    });
    client.readSkillPreview = vi.fn().mockResolvedValue({
      path: "/home/u/.gemini/config/skills/user-global-skill/SKILL.md",
      content: "# Skill Docs",
      size_bytes: 12,
      truncated: false,
    });

    const unmount = await mountApp(root, client);
    try {
      // 1. Staged ("M ") renders Unstage button while unstaged (" M") renders Stage button
      root.querySelector<HTMLButtonElement>("[data-action='toggle-diff-drawer']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(
        root.querySelector("[data-action='git-unstage-file'][data-file-path='staged.ts']"),
      ).not.toBeNull();
      expect(
        root.querySelector("[data-action='git-stage-file'][data-file-path='unstaged.ts']"),
      ).not.toBeNull();

      // 2. conversation_updated updates breadcrumb & preserves open <details> without rebuilding chat DOM
      emit({ type: "turn_started", local_id: "conv-1", turn_id: "t-title", pid: 77 });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-title",
        delta: "Reasoning step",
        step: {
          step_index: 1,
          kind: "thinking",
          status: "done",
          text: "Reasoning step",
          tool_name: null,
          tool_params_json: null,
          tool_output: null,
          error_message: null,
          duration_seconds: 0.2,
        },
      });
      const details = root.querySelector<HTMLDetailsElement>("details.rg-step-row")!;
      expect(details).not.toBeNull();
      details.open = true;
      emit({
        type: "conversation_updated",
        conversation: {
          local_id: "conv-1",
          agy_conversation_id: "agy-1",
          project_id: "proj-1",
          title: "AI Synthesized Title",
          pinned: false,
          created_at_ms: 1000,
          updated_at_ms: 2000,
          model: "gemini-4-carbon-high",
          effort: "high",
          mode: "request-review",
          last_usage: null,
          is_running: false,
        },
      });
      expect(root.querySelector(".rg-breadcrumb-conv")?.textContent).toBe(
        "AI Synthesized Title",
      );
      expect(details.isConnected).toBe(true);
      expect(details.open).toBe(true);

      // 3. Remove button appears for Global user skill but NOT Plugins skill, and open-skill-doc passes projId
      root.querySelector<HTMLButtonElement>("[data-action='open-settings']")!.click();
      root.querySelector<HTMLButtonElement>("[data-settings-tab='conversations']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(
        root.querySelector(
          "[data-action='remove-user-skill'][data-skill-name='user-global-skill']",
        ),
      ).not.toBeNull();
      expect(
        root.querySelector(
          "[data-action='remove-user-skill'][data-skill-name='plugin-skill']",
        ),
      ).toBeNull();

      root
        .querySelector<HTMLButtonElement>(
          "[data-action='open-skill-doc'][data-skill-name='user-global-skill']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();
      expect(client.readSkillPreview).toHaveBeenCalledWith(
        "user-global-skill",
        "proj-1",
      );

      // 4. Autonomous timer wakeup turn renders subtle wakeup pill without fake Undo buttons
      emit({
        type: "turn_started",
        local_id: "conv-1",
        turn_id: "t-timer-wake",
        pid: 77,
        user_text: "⏱ Check GitHub Actions status",
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-timer-wake",
        delta: "Workflow passed!",
        step: {
          step_index: 1,
          kind: "agent-response",
          status: "done",
          text: "Workflow passed!",
          tool_name: null,
          tool_params_json: null,
          tool_output: null,
          error_message: null,
          duration_seconds: 0.4,
        },
      });
      emit({
        type: "turn_finished",
        local_id: "conv-1",
        turn_id: "t-timer-wake",
        status: "SUCCESS",
        usage: null,
        denied_actions: [],
        error: null,
      });
      const wakeupTurn = root.querySelector<HTMLElement>(
        "article.rg-turn[data-turn-id='t-timer-wake']",
      )!;
      expect(wakeupTurn).not.toBeNull();
      expect(wakeupTurn.querySelector(".rg-wakeup-pill")?.textContent).toContain(
        "Check GitHub Actions status",
      );
      expect(wakeupTurn.querySelector("[data-action='undo-turn']")).toBeNull();
    } finally {
      unmount();
      root.remove();
      vi.unstubAllGlobals();
    }
  });

  it("indents project conversations, separates command/output with Empty log, prevents false stall on active commands, and tracks held schedule timers", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2027-01-02T09:00:00Z"));
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      cb(16);
      return 1;
    });
    document.body.innerHTML = `<div id="app"></div>`;
    const root = document.getElementById("app")!;
    const { client, emit } = createMockClient();
    const unmount = await mountApp(root, client);

    try {
      // 1. Project conversations render inside indented .rg-project-convs container
      const nestedConvs = root.querySelectorAll(
        ".rg-project-group .rg-project-convs .rg-conv-item",
      );
      expect(nestedConvs.length).toBeGreaterThan(0);

      // 2. Active long-running command suppresses false "may be stalled" past 60s and ticks per-step elapsed
      emit({
        type: "turn_started",
        local_id: "conv-1",
        turn_id: "t-long",
        pid: 88,
      });
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-long",
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "active",
          text: "",
          tool_name: "run_command",
          tool_params_json: JSON.stringify({ CommandLine: "cargo test --release" }),
          tool_output: "",
          error_message: null,
          duration_seconds: null,
        },
      });

      const stepBody = root.querySelector<HTMLElement>(
        "[data-step-key='t-long:1:tool']",
      )!;
      expect(stepBody.querySelector(".rg-step-section.is-command")?.textContent).toContain(
        "cargo test --release",
      );
      expect(stepBody.querySelector(".rg-step-section.is-output")?.textContent).toContain(
        "Running",
      );

      // Advance 65s without stdout -> must NOT false-flag stalled while command step is active!
      vi.advanceTimersByTime(65_000);
      const liveBar = root.querySelector<HTMLElement>("#live-turn-progress-bar");
      expect(liveBar).not.toBeNull();
      expect(liveBar?.classList.contains("is-stalled")).toBe(false);
      expect(liveBar?.textContent).not.toContain("may be stalled");
      expect(
        root.querySelector<HTMLElement>("[data-step-elapsed-key='t-long:1:tool']")
          ?.textContent,
      ).toBe("1m 5s");

      // 3. Command finishes with no output -> separated Command vs Output shows explicit "Empty log"
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-long",
        delta: null,
        step: {
          step_index: 1,
          kind: "tool",
          status: "done",
          text: "",
          tool_name: "run_command",
          tool_params_json: JSON.stringify({ CommandLine: "cargo test --release" }),
          tool_output: "",
          error_message: null,
          duration_seconds: 65,
        },
      });
      const doneBody = root.querySelector<HTMLElement>(
        "[data-step-key='t-long:1:tool']",
      )!;
      expect(doneBody.querySelector(".rg-step-section.is-command")?.textContent).toContain(
        "cargo test --release",
      );
      expect(doneBody.querySelector(".rg-step-section.is-output")?.textContent).toContain(
        "Empty log",
      );

      // Right Side Panel Tasks tab also shows Empty log cleanly
      root.querySelector<HTMLButtonElement>("[data-action='inspect-step-task']")!.click();
      await Promise.resolve();
      expect(
        root.querySelector<HTMLElement>("#right-panel-task-output")?.textContent,
      ).toContain("Empty log");

      // 4. Schedule tool renders clear timer summary, and held background_activity shows live countdown & Stop
      emit({
        type: "step_delta",
        local_id: "conv-1",
        turn_id: "t-long",
        delta: null,
        step: {
          step_index: 2,
          kind: "tool",
          status: "done",
          text: "",
          tool_name: "schedule",
          tool_params_json: JSON.stringify({
            DurationSeconds: 180,
            Prompt: "Check release build",
          }),
          tool_output: "Scheduled one-shot timer.",
          error_message: null,
          duration_seconds: 0.1,
        },
      });
      const schedRow = root.querySelectorAll(".rg-step-row")[1];
      expect(schedRow?.textContent).toContain("Scheduled");
      expect(schedRow?.textContent).toContain("3m");

      const now = Date.now();
      emit({
        type: "turn_finished",
        local_id: "conv-1",
        turn_id: "t-long",
        status: "SUCCESS",
        usage: null,
        denied_actions: [],
        error: null,
      });
      emit({
        type: "background_activity",
        local_id: "conv-1",
        holding: true,
        timers: [
          {
            id: "step-2",
            label: "Check release build",
            duration_seconds: 180,
            cron_expression: null,
            started_at_ms: now,
            fire_at_ms: now + 180_000,
          },
        ],
        tasks: [],
      });

      const bgBar = root.querySelector<HTMLElement>("#live-bg-activity-bar");
      expect(bgBar).not.toBeNull();
      expect(bgBar?.textContent).toContain("Check release build");
      expect(bgBar?.textContent).toContain("3m left");

      // Sidebar keeps active indicator instead of finished timestamp while holding timer
      const convRow = root.querySelector<HTMLElement>(
        ".rg-conv-item[data-conv-id='conv-1']",
      )!;
      expect(convRow.querySelector(".rg-conv-running")).not.toBeNull();
      expect(convRow.querySelector(".rg-conv-age")).toBeNull();

      // Composer Stop button activates when held by background timer/task & draft empty
      expect(
        root
          .querySelector<HTMLButtonElement>("[data-action='send-or-stop']")
          ?.classList.contains("is-stop"),
      ).toBe(true);

      // Advance 15s -> countdown ticks to 2m 45s left
      vi.advanceTimersByTime(15_000);
      expect(
        root.querySelector<HTMLElement>("#live-bg-activity-bar")?.textContent,
      ).toContain("2m 45s left");

      // Clicking Stop on background bar stops backend & clears bar
      root
        .querySelector<HTMLButtonElement>(
          "#live-bg-activity-bar [data-action='stop-bg-conv']",
        )!
        .click();
      await Promise.resolve();
      await Promise.resolve();
      expect(client.stopChatGeneration).toHaveBeenCalledWith("conv-1");
      expect(root.querySelector("#live-bg-activity-bar")).toBeNull();
    } finally {
      unmount();
      root.remove();
      vi.unstubAllGlobals();
      vi.useRealTimers();
    }
  });

  it("lazy-loads older chat turns on scroll up, preserves scroll anchor, and toggles scroll-to-bottom button", async () => {
    const mkTurn = (n: number) => ({
      turn_id: `step-${n}`,
      user_text: `Message ${n}`,
      created_at_ms: n * 1000,
      steps: [
        {
          step_index: 1,
          kind: "agent-response" as const,
          status: "done" as const,
          text: `Reply ${n}`,
          tool_name: null,
          tool_params_json: null,
          error_message: null,
          duration_seconds: 0.2,
        },
      ],
      usage: null,
      denied_actions: [],
    });
    const allTurns = Array.from({ length: 55 }, (_, i) => mkTurn(i + 1));

    const { client } = createMockClient();
    client.getConversationTranscriptPage = vi.fn().mockImplementation(
      async (convId: string, limit = 25, beforeTurnId?: string | null) => {
        const end = beforeTurnId
          ? Math.max(0, allTurns.findIndex((t) => t.turn_id === beforeTurnId))
          : allTurns.length;
        const start = Math.max(0, end - limit);
        return {
          local_id: convId,
          turns: allTurns.slice(start, end),
          has_more_older: start > 0,
          total_turns: allTurns.length,
          oldest_loaded_index: start,
        };
      },
    );

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      // Initially renders only the latest 25 turns so chat starts compact
      let renderedTurns = root.querySelectorAll(".rg-turn");
      expect(renderedTurns.length).toBe(25);
      expect(renderedTurns[0].getAttribute("data-turn-id")).toBe("step-31");
      expect(renderedTurns[24].getAttribute("data-turn-id")).toBe("step-55");
      expect(root.querySelector("#chat-older-loader")).not.toBeNull();

      // Simulate scrollable container scrolled away from bottom and up to top
      const scroller = root.querySelector<HTMLElement>("#chat-scroll-container")!;
      let curScrollHeight = 2000;
      let curClientHeight = 500;
      Object.defineProperty(scroller, "scrollHeight", {
        configurable: true,
        get: () => curScrollHeight,
      });
      Object.defineProperty(scroller, "clientHeight", {
        configurable: true,
        get: () => curClientHeight,
      });

      // Scroll slightly up -> floating scroll-to-bottom button becomes visible
      scroller.scrollTop = 900;
      scroller.dispatchEvent(new Event("scroll", { bubbles: true }));
      const scrollBottomBtn = root.querySelector<HTMLButtonElement>("#chat-scroll-bottom-btn")!;
      expect(scrollBottomBtn).not.toBeNull();
      expect(scrollBottomBtn.classList.contains("is-hidden")).toBe(false);

      // Click scroll-to-bottom -> jumps to bottom & hides button
      scrollBottomBtn.click();
      expect(scroller.scrollTop).toBe(curScrollHeight);
      expect(scrollBottomBtn.classList.contains("is-hidden")).toBe(true);

      // Now scroll near top -> automatically fetches older 25 turns (step-6..step-30) and preserves scroll anchor
      Object.defineProperty(scroller, "scrollHeight", {
        configurable: true,
        get: () => 2000 + Math.max(0, scroller.querySelectorAll(".rg-turn").length - 25) * 60,
      });

      scroller.scrollTop = 40;
      scroller.dispatchEvent(new Event("scroll", { bubbles: true }));
      await Promise.resolve();
      await Promise.resolve();

      renderedTurns = root.querySelectorAll(".rg-turn");
      expect(renderedTurns.length).toBe(50);
      expect(renderedTurns[0].getAttribute("data-turn-id")).toBe("step-6");
      expect(scroller.scrollTop).toBe(40 + 25 * 60);
      expect(root.querySelector("#chat-older-loader")).not.toBeNull();

      // Load remaining oldest 5 turns via click fallback too
      root.querySelector<HTMLButtonElement>("[data-action='load-older-turns']")!.click();
      await Promise.resolve();
      await Promise.resolve();

      renderedTurns = root.querySelectorAll(".rg-turn");
      expect(renderedTurns.length).toBe(55);
      expect(renderedTurns[0].getAttribute("data-turn-id")).toBe("step-1");
      expect(root.querySelector("#chat-older-loader")).toBeNull();
    } finally {
      unmount();
      root.remove();
    }
  });

  it("exposes Copy on user chat hover and confirms Undo via centered dialog before rolling back", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", {
      clipboard: { writeText },
    });
    const { client } = createMockClient();
    client.getConversationTranscriptPage = vi.fn().mockResolvedValue({
      local_id: "conv-1",
      turns: [
        {
          turn_id: "t-1",
          user_text: "Prompt pertama saya",
          created_at_ms: 1000,
          steps: [
            {
              step_index: 1,
              kind: "agent-response",
              status: "done",
              text: "Jawaban satu",
              tool_name: null,
              tool_params_json: null,
              error_message: null,
              duration_seconds: 0.3,
            },
          ],
          usage: null,
          denied_actions: [],
        },
        {
          turn_id: "t-2",
          user_text: "Prompt kedua saya",
          created_at_ms: 2000,
          steps: [
            {
              step_index: 1,
              kind: "agent-response",
              status: "done",
              text: "Jawaban dua",
              tool_name: null,
              tool_params_json: null,
              error_message: null,
              duration_seconds: 0.2,
            },
          ],
          usage: null,
          denied_actions: [],
        },
      ],
      has_more_older: false,
      total_turns: 2,
      oldest_loaded_index: 0,
    });
    client.undoConversationTurn = vi.fn().mockResolvedValue({
      transcript: { local_id: "conv-1", turns: [] },
      restored_prompt: "Prompt pertama saya",
    });

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      const userCopyBtn = root.querySelector<HTMLButtonElement>(
        ".rg-turn[data-turn-id='t-1'] .rg-user-msg-row [data-action='copy-turn']",
      )!;
      expect(userCopyBtn).not.toBeNull();
      userCopyBtn.click();
      await Promise.resolve();
      expect(writeText).toHaveBeenCalledWith("Prompt pertama saya");
      expect(userCopyBtn.textContent).toContain("Copied");

      // Double-click Copy within timer must still reset cleanly back to "Copy"
      vi.useFakeTimers();
      try {
        userCopyBtn.click();
        await Promise.resolve();
        vi.advanceTimersByTime(1500);
        expect(userCopyBtn.textContent?.trim()).toBe("Copy");
      } finally {
        vi.useRealTimers();
      }

      // Clicking Undo on t-1 opens confirmation dialog showing downstream impact & does NOT call undo yet
      const userUndoBtn = root.querySelector<HTMLButtonElement>(
        ".rg-turn[data-turn-id='t-1'] .rg-user-msg-row [data-action='undo-turn']",
      )!;
      userUndoBtn.click();

      const dialog = root.querySelector<HTMLElement>("#undo-confirm-modal-slot .rg-confirm-modal")!;
      expect(dialog).not.toBeNull();
      expect(dialog.textContent).toContain("1");
      expect(dialog.textContent).toContain("Prompt pertama saya");
      expect(client.undoConversationTurn).not.toHaveBeenCalled();

      // Clicking inside dialog does NOT close it; clicking backdrop DOES close it
      root.querySelector<HTMLElement>(".rg-confirm-title")!.click();
      expect(root.querySelector("#undo-confirm-modal-slot .rg-confirm-modal")).not.toBeNull();
      root.querySelector<HTMLElement>(".rg-confirm-backdrop")!.click();
      expect(root.querySelector("#undo-confirm-modal-slot .rg-confirm-modal")).toBeNull();
      expect(client.undoConversationTurn).not.toHaveBeenCalled();

      // Cancel keeps transcript intact
      userUndoBtn.click();
      root.querySelector<HTMLButtonElement>("[data-action='cancel-undo-turn']")!.click();
      expect(root.querySelector("#undo-confirm-modal-slot .rg-confirm-modal")).toBeNull();
      expect(root.querySelectorAll(".rg-turn").length).toBe(2);
      expect(client.undoConversationTurn).not.toHaveBeenCalled();

      // Escape dismisses dialog too
      userUndoBtn.click();
      expect(root.querySelector("#undo-confirm-modal-slot .rg-confirm-modal")).not.toBeNull();
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      expect(root.querySelector("#undo-confirm-modal-slot .rg-confirm-modal")).toBeNull();
      expect(client.undoConversationTurn).not.toHaveBeenCalled();

      // Confirm executes undo
      userUndoBtn.click();
      root.querySelector<HTMLButtonElement>("[data-action='confirm-undo-turn']")!.click();
      await Promise.resolve();
      await Promise.resolve();
      expect(client.undoConversationTurn).toHaveBeenCalledWith("conv-1", "t-1", "Prompt pertama saya");
      expect(root.querySelector<HTMLTextAreaElement>("#composer-input")?.value).toBe("Prompt pertama saya");
    } finally {
      unmount();
      root.remove();
      vi.unstubAllGlobals();
    }
  });

  it("expands client window on Ctrl+F jump, shows loaded-only hint, and prevents async older-page race after undo", async () => {
    const mkTurn = (n: number) => ({
      turn_id: `w-step-${n}`,
      user_text: n === 3 ? "needle-earlier-turn" : `Msg ${n}`,
      created_at_ms: n * 1000,
      steps: [],
      usage: null,
      denied_actions: [],
    });
    const full40 = Array.from({ length: 40 }, (_, i) => mkTurn(i + 1));

    const { client } = createMockClient();
    client.getConversationTranscript = vi.fn().mockResolvedValue({
      local_id: "conv-1",
      turns: full40,
    });

    const root = document.createElement("div");
    document.body.appendChild(root);
    const unmount = await mountApp(root, client);

    try {
      await Promise.resolve();
      await Promise.resolve();

      // Initially client window shows only latest 25 turns (w-step-16..40)
      expect(root.querySelector("[data-turn-id='w-step-3']")).toBeNull();

      // Ctrl+F searching for needle-earlier-turn expands window so match turn mounts
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, bubbles: true }));
      const findInp = root.querySelector<HTMLInputElement>("#chat-find-input")!;
      findInp.value = "needle-earlier-turn";
      findInp.dispatchEvent(new Event("input", { bubbles: true }));
      expect(root.querySelector("[data-search-turn-idx='2'][data-turn-id='w-step-3'], [data-search-turn-idx='2'] [data-turn-id='w-step-3']")).not.toBeNull();
    } finally {
      unmount();
      root.remove();
    }

    // Async race test: confirm undo while older-page fetch is in-flight must discard stale older page
    let resolveOlder!: (val: {
      local_id: string;
      turns: ReturnType<typeof mkTurn>[];
      has_more_older: boolean;
      total_turns: number;
      oldest_loaded_index: number;
    }) => void;
    const mock2 = createMockClient();
    mock2.client.getConversationTranscriptPage = vi
      .fn()
      .mockResolvedValueOnce({
        local_id: "conv-1",
        turns: full40.slice(15),
        has_more_older: true,
        total_turns: 40,
        oldest_loaded_index: 15,
      })
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveOlder = resolve;
          }),
      );
    mock2.client.undoConversationTurn = vi.fn().mockResolvedValue({
      transcript: {
        local_id: "conv-1",
        turns: [],
        has_more_older: false,
        total_turns: 0,
        oldest_loaded_index: 0,
      },
      restored_prompt: "Msg 16",
    });

    const root2 = document.createElement("div");
    document.body.appendChild(root2);
    const unmount2 = await mountApp(root2, mock2.client);
    try {
      await Promise.resolve();
      await Promise.resolve();

      expect(root2.querySelector(".rg-turn")).not.toBeNull();
      root2.querySelector<HTMLButtonElement>("[data-action='load-older-turns']")!.click();
      await Promise.resolve();

      // Confirm undo while page request is in-flight
      root2.querySelector<HTMLButtonElement>("[data-turn-id='w-step-16'] [data-action='undo-turn']")!.click();
      root2.querySelector<HTMLButtonElement>("[data-action='confirm-undo-turn']")!.click();
      await Promise.resolve();
      await Promise.resolve();

      // Now stale older page resolves -> must NOT resurrect old turns!
      resolveOlder({
        local_id: "conv-1",
        turns: full40.slice(0, 15),
        has_more_older: false,
        total_turns: 40,
        oldest_loaded_index: 0,
      });
      await Promise.resolve();
      await Promise.resolve();
      expect(root2.querySelectorAll(".rg-turn").length).toBe(0);
    } finally {
      unmount2();
      root2.remove();
    }
  });
});
