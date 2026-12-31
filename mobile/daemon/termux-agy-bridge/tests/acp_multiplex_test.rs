use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;
use termux_agy_bridge::acp::AcpSupervisor;
use termux_agy_bridge::server::{build_router, AppState};
use termux_agy_bridge::state::BridgeEvent;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const TEST_TOKEN: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";

fn write_mock_acp_script_with_opts(
    dir: &TempDir,
    log_path: &PathBuf,
    fail_auth_once: bool,
) -> PathBuf {
    let script_path = dir.path().join("mock_agy.py");
    let auth_flag_path = dir.path().join("auth_failed_once.flag");
    let script = format!(
        r#"#!/usr/bin/env python3
import sys, os, json, threading, time

LOG = {log:?}
AUTH_FLAG = {auth_flag:?}
FAIL_AUTH_ONCE = {fail_auth_once}
def log(msg):
    with open(LOG, "a") as f:
        f.write(msg + "\n")

mode_file = sys.argv
if len(sys.argv) > 1 and sys.argv[1] == "--version":
    print("1.6.4-mock")
    sys.exit(0)
if len(sys.argv) > 1 and sys.argv[1] == "usage":
    print(json.dumps({{"status":"SUCCESS","response":"ok","command":{{"name":"usage","data":{{"description":"Quota","groups":[]}}}}}}))
    sys.exit(0)
if len(sys.argv) > 1 and sys.argv[1] == "models":
    print("gemini-4-neon-high\tGemini Neon (High)")
    sys.exit(0)

# ACP mode (`agy acp --stdio`)
lock = threading.Lock()
def emit(obj):
    with lock:
        sys.stdout.write(json.dumps(obj) + "\n")
        sys.stdout.flush()

pending_perm_events = {{}}

def run_prompt(rpc_id, sid, text):
    if text == "CRASH_WITH_NOISE":
        with lock:
            sys.stdout.write("WARN not valid json noise line\n")
            sys.stdout.flush()
        emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"before_crash"}}}}}}}})
        time.sleep(0.05)
        os._exit(42)

    if text == "ASK_SAFE_AND_RISKY_PERM":
        for idx, (cmd_str, kind_str) in enumerate([("ls -la", "execute"), ("rm -rf /tmp/danger", "execute")]):
            perm_rpc_id = f"perm-{{sid}}-{{idx}}"
            ev = threading.Event()
            pending_perm_events[perm_rpc_id] = ev
            emit({{"jsonrpc":"2.0","id":perm_rpc_id,"method":"session/request_permission","params":{{"sessionId":sid,"toolCall":{{"toolCallId":f"call-{{idx}}","name":"run_command","title":cmd_str,"kind":kind_str,"args":{{"CommandLine":cmd_str}}}},"options":[{{"optionId":"allow","name":"Allow","kind":"allow_once"}},{{"optionId":"deny","name":"Deny","kind":"reject_once"}}]}}}})
            ev.wait(timeout=5)
            outcome = getattr(ev, "outcome", "none")
            emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":f"{{idx}}={{outcome}};"}}}}}}}})
        emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"stopReason":"end_turn"}}}})
        return

    if text == "ASK_PERM":
        perm_rpc_id = f"perm-{{sid}}"
        ev = threading.Event()
        pending_perm_events[perm_rpc_id] = ev
        emit({{"jsonrpc":"2.0","id":perm_rpc_id,"method":"session/request_permission","params":{{"sessionId":sid,"toolCall":{{"toolCallId":"call-1","name":"run_command","title":"echo ok","kind":"execute","args":{{"CommandLine":"echo ok"}}}},"options":[{{"optionId":"allow","name":"Allow","kind":"allow_once"}},{{"optionId":"deny","name":"Deny","kind":"reject_once"}}]}}}})
        ev.wait(timeout=5)
        outcome = getattr(ev, "outcome", "none")
        emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"perm=" + str(outcome)}}}}}}}})
        emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"stopReason":"end_turn"}}}})
        return

    emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"chunk1-" + sid}}}}}}}})
    time.sleep(0.25)
    emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"chunk2-" + sid}}}}}}}})
    emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"stopReason":"end_turn"}}}})

counter = 0
for raw in sys.stdin:
    line = raw.strip()
    if not line:
        continue
    msg = json.loads(line)
    method = msg.get("method")
    rpc_id = msg.get("id")
    if method:
        log(method + ":" + json.dumps(msg.get("params", {{}})))
    if method is None and rpc_id in pending_perm_events:
        ev = pending_perm_events.pop(rpc_id)
        ev.outcome = msg.get("result", {{}}).get("outcome", {{}}).get("optionId", "unknown")
        ev.set()
        continue
    if method == "initialize":
        emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"protocolVersion":1}}}})
    elif method == "authenticate":
        if FAIL_AUTH_ONCE and not os.path.exists(AUTH_FLAG):
            with open(AUTH_FLAG, "w") as f:
                f.write("failed")
            emit({{"jsonrpc":"2.0","id":rpc_id,"error":{{"code":-32000,"message":"Not signed in"}}}})
        else:
            emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"_meta":{{"antigravity":{{"tier":{{"name":"Google AI Ultra"}}}}}}}}}})
    elif method == "session/new":
        counter += 1
        sid = f"sess-{{counter}}"
        emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"sessionId":sid,"models":{{"currentModelId":"gemini-4-neon-high","availableModels":[]}},"modes":{{"currentModeId":"default","availableModes":[{{"id":"default"}},{{"id":"accept-edits"}},{{"id":"plan"}}]}}}}}})
        def emit_cmds(target_sid):
            time.sleep(0.02)
            emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":target_sid,"update":{{"sessionUpdate":"available_commands_update","availableCommands":[{{"name":"brainstorming","description":"Brainstorm workflow"}},{{"name":"plan","description":"Switch mode"}}]}}}}}})
        threading.Thread(target=emit_cmds, args=(sid,), daemon=True).start()
    elif method == "session/load":
        sid = msg["params"]["sessionId"]
        if sid == "cold-hist":
            emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"user_message_chunk","content":{{"type":"text","text":"Explain this repo"}}}}}}}})
            emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"hist-1 "}}}}}}}})
            emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"hist-2"}}}}}}}})
        emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"sessionId":sid}}}})
    elif method == "session/list":
        emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{"sessions":[]}}}})
    elif method == "session/set_mode":
        mode_id = msg.get("params", {{}}).get("modeId")
        sid = msg.get("params", {{}}).get("sessionId")
        if mode_id == "auto":
            emit({{"jsonrpc":"2.0","id":rpc_id,"error":{{"code":-32602,"message":"Auto mode is not available: it needs the OS terminal sandbox and may not be rolled out to you yet"}}}})
        else:
            emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{}}}})
            if sid:
                emit({{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":sid,"update":{{"sessionUpdate":"current_mode_update","currentModeId":mode_id}}}}}})
    elif method == "session/set_config_option":
        if msg.get("params", {{}}).get("value") == "invalid-model":
            emit({{"jsonrpc":"2.0","id":rpc_id,"error":{{"code":-32602,"message":"Unknown model"}}}})
        else:
            emit({{"jsonrpc":"2.0","id":rpc_id,"result":{{}}}})
    elif method == "session/prompt":
        sid = msg["params"]["sessionId"]
        text = msg["params"]["prompt"][0]["text"]
        threading.Thread(target=run_prompt, args=(rpc_id, sid, text), daemon=True).start()
"#,
        log = log_path.to_string_lossy(),
        auth_flag = auth_flag_path.to_string_lossy(),
        fail_auth_once = if fail_auth_once { "True" } else { "False" }
    );
    fs::write(&script_path, script).unwrap();
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();
    script_path
}

async fn start_test_server(dir: &TempDir) -> (std::net::SocketAddr, PathBuf, AcpSupervisor) {
    start_test_server_opts(dir, false).await
}

async fn start_test_server_opts(
    dir: &TempDir,
    fail_auth_once: bool,
) -> (std::net::SocketAddr, PathBuf, AcpSupervisor) {
    let log_path = dir.path().join("acp_calls.log");
    let script = write_mock_acp_script_with_opts(dir, &log_path, fail_auth_once);
    let (tx, _) = broadcast::channel::<BridgeEvent>(256);
    let supervisor = AcpSupervisor::spawn(script, tx.clone());
    let state = AppState {
        supervisor: supervisor.clone(),
        token: Arc::new(TEST_TOKEN.as_bytes().to_vec()),
        allowed_roots: Arc::new(vec![dir.path().to_path_buf()]),
        events_tx: tx,
    };
    let app = build_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, log_path, supervisor)
}

async fn http_raw_get(addr: std::net::SocketAddr, path: &str, auth: Option<&str>) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(h) = auth {
        req.push_str(&format!("Authorization: {h}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).await.unwrap();
    let (head, body) = resp.split_once("\r\n\r\n").unwrap_or((&resp, ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    (status, body.to_string())
}

struct WsInbox<S> {
    ws: S,
    buf: Vec<Value>,
}

impl<S> WsInbox<S>
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
        + futures_util::Sink<Message>
        + Unpin,
    <S as futures_util::Sink<Message>>::Error: std::fmt::Debug,
{
    fn new(ws: S) -> Self {
        Self {
            ws,
            buf: Vec::new(),
        }
    }

    async fn send_json(&mut self, val: Value) {
        self.ws.send(Message::Text(val.to_string())).await.unwrap();
    }

    async fn next_matching<F>(&mut self, mut pred: F) -> Value
    where
        F: FnMut(&Value) -> bool,
    {
        if let Some(idx) = self.buf.iter().position(&mut pred) {
            return self.buf.remove(idx);
        }
        timeout(Duration::from_secs(5), async {
            while let Some(Ok(Message::Text(txt))) = self.ws.next().await {
                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    if pred(&v) {
                        return v;
                    }
                    self.buf.push(v);
                }
            }
            panic!("WebSocket ended before predicate matched");
        })
        .await
        .expect("timed out waiting for WebSocket event")
    }
}

#[tokio::test]
async fn test_http_auth_rejects_missing_token_and_health_is_minimal() {
    let dir = TempDir::new().unwrap();
    let (addr, _log, sup) = start_test_server(&dir).await;

    let (st, body) = http_raw_get(addr, "/health", None).await;
    assert_eq!(st, 200);
    let parsed: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["ok"], true);
    assert!(parsed.get("auth_tier").is_none());

    let (st_unauth, _) = http_raw_get(addr, "/api/status", None).await;
    assert_eq!(st_unauth, 401);

    let (st_ok, status_body) =
        http_raw_get(addr, "/api/status", Some(&format!("Bearer {TEST_TOKEN}"))).await;
    assert_eq!(st_ok, 200);
    let status_json: Value = serde_json::from_str(&status_body).unwrap();
    assert!(status_json.get("active_sessions").is_some());
    sup.shutdown().await;
}

#[tokio::test]
async fn test_attach_replays_live_session_without_acp_load() {
    let dir = TempDir::new().unwrap();
    let (addr, log_path, sup) = start_test_server(&dir).await;

    let url = format!("ws://{addr}/ws?token={TEST_TOKEN}");
    let (raw_ws, _) = connect_async(&url).await.unwrap();
    let mut ws = WsInbox::new(raw_ws);

    ws.send_json(json!({"type":"session.new","client_req_id":"r1","cwd":dir.path()}))
        .await;
    let ready = ws.next_matching(|v| v["event"] == "session.ready").await;
    let sid = ready["session_id"].as_str().unwrap().to_string();

    ws.send_json(json!({"type":"session.prompt","session_id":sid,"text":"hello"}))
        .await;
    let _c1 = ws
        .next_matching(|v| v["event"] == "step.delta" && v["session_id"] == sid)
        .await;

    // Request both attach and load for the already-live session.
    ws.send_json(json!({"type":"session.attach","session_id":sid}))
        .await;
    let replay1 = ws
        .next_matching(|v| v["event"] == "session.replay" && v["session_id"] == sid)
        .await;
    assert!(!replay1["events"].as_array().unwrap().is_empty());

    ws.send_json(json!({"type":"session.load","session_id":sid,"cwd":dir.path()}))
        .await;
    let _replay2 = ws
        .next_matching(|v| v["event"] == "session.replay" && v["session_id"] == sid)
        .await;

    let _done = ws
        .next_matching(|v| v["event"] == "turn.done" && v["session_id"] == sid)
        .await;

    let log_text = fs::read_to_string(&log_path).unwrap();
    assert!(
        !log_text.contains("session/load"),
        "Must NOT call ACP session/load on already-live session, log was:\n{log_text}"
    );
    sup.shutdown().await;
}

#[tokio::test]
async fn test_disconnect_preserves_request_review_permission_and_turbo_isolates_per_session() {
    let dir = TempDir::new().unwrap();
    let (addr, _log, sup) = start_test_server(&dir).await;
    let url = format!("ws://{addr}/ws?token={TEST_TOKEN}");
    let (raw_ws, _) = connect_async(&url).await.unwrap();
    let mut ws = WsInbox::new(raw_ws);

    // Create Session A in RequestReview
    ws.send_json(
        json!({"type":"session.new","client_req_id":"a","cwd":dir.path(),"execution_mode":"request_review"}),
    )
    .await;
    let sid_a = ws.next_matching(|v| v["client_req_id"] == "a").await["session_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Create Session B in Turbo
    ws.send_json(
        json!({"type":"session.new","client_req_id":"b","cwd":dir.path(),"execution_mode":"turbo"}),
    )
    .await;
    let sid_b = ws.next_matching(|v| v["client_req_id"] == "b").await["session_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Start ASK_PERM on both concurrently
    ws.send_json(json!({"type":"session.prompt","session_id":sid_b,"text":"ASK_PERM"}))
        .await;
    ws.send_json(json!({"type":"session.prompt","session_id":sid_a,"text":"ASK_PERM"}))
        .await;

    // Session B (Turbo) must finish without waiting for user reply.
    let done_b = ws
        .next_matching(|v| v["event"] == "turn.done" && v["session_id"] == sid_b)
        .await;
    assert_eq!(done_b["stop_reason"], "end_turn");

    // Session A (RequestReview) must pause and emit permission.request (buffered safely regardless of arrival order).
    let perm_a = ws
        .next_matching(|v| v["event"] == "permission.request" && v["session_id"] == sid_a)
        .await;
    let req_id = perm_a["request_id"].as_str().unwrap().to_string();

    // Simulate client disconnecting (scrolling YouTube Shorts) while permission is pending.
    drop(ws);
    tokio::time::sleep(Duration::from_millis(120)).await;

    // Reconnect and attach Session A: permission MUST still be pending (never auto-approved).
    let (raw_ws2, _) = connect_async(&url).await.unwrap();
    let mut ws2 = WsInbox::new(raw_ws2);
    ws2.send_json(json!({"type":"session.attach","session_id":sid_a}))
        .await;
    let replay_a = ws2
        .next_matching(|v| v["event"] == "session.replay" && v["session_id"] == sid_a)
        .await;
    assert_eq!(replay_a["pending_permissions"].as_array().unwrap().len(), 1);
    assert_eq!(replay_a["pending_permissions"][0]["request_id"], req_id);

    // Reply allow and verify turn completes.
    ws2.send_json(
        json!({"type":"permission.reply","session_id":sid_a,"request_id":req_id,"option_id":"allow"}),
    )
    .await;
    let done_a = ws2
        .next_matching(|v| v["event"] == "turn.done" && v["session_id"] == sid_a)
        .await;
    assert_eq!(done_a["stop_reason"], "end_turn");
    sup.shutdown().await;
}

#[tokio::test]
async fn test_acp_reader_ignores_garbage_lines_and_emits_error_on_exit() {
    let dir = TempDir::new().unwrap();
    let (addr, _log, sup) = start_test_server(&dir).await;
    let url = format!("ws://{addr}/ws?token={TEST_TOKEN}");
    let (raw_ws, _) = connect_async(&url).await.unwrap();
    let mut ws = WsInbox::new(raw_ws);

    ws.send_json(json!({"type":"session.new","client_req_id":"c","cwd":dir.path()}))
        .await;
    let sid = ws.next_matching(|v| v["client_req_id"] == "c").await["session_id"]
        .as_str()
        .unwrap()
        .to_string();

    ws.send_json(json!({"type":"session.prompt","session_id":sid,"text":"CRASH_WITH_NOISE"}))
        .await;

    let delta = ws
        .next_matching(|v| v["event"] == "step.delta" && v["session_id"] == sid)
        .await;
    assert_eq!(delta["text_delta"], "before_crash");

    let err_ev = ws.next_matching(|v| v["event"] == "bridge.error").await;
    assert_eq!(err_ev["code"], "acp_exited");
    assert_eq!(err_ev["recoverable"], true);

    // Status should recover session back to idle rather than leaving it stuck Running.
    let (_st, status_body) =
        http_raw_get(addr, "/api/status", Some(&format!("Bearer {TEST_TOKEN}"))).await;
    let status_json: Value = serde_json::from_str(&status_body).unwrap();
    let active = status_json["active_sessions"].as_array().unwrap();
    assert!(active
        .iter()
        .all(|s| s["status"].as_str() == Some("idle")));
    sup.shutdown().await;
}

#[tokio::test]
async fn test_ensure_ready_recovers_after_auth_error() {
    let dir = TempDir::new().unwrap();
    let (addr, _log, sup) = start_test_server_opts(&dir, true).await;
    let url = format!("ws://{addr}/ws?token={TEST_TOKEN}");
    let (raw_ws, _) = connect_async(&url).await.unwrap();
    let mut ws = WsInbox::new(raw_ws);

    ws.send_json(json!({"type":"session.new","client_req_id":"r-fail","cwd":dir.path()}))
        .await;
    let auth_err = ws
        .next_matching(|v| v["event"] == "bridge.error" && v["code"] == "auth_required")
        .await;
    assert_eq!(auth_err["code"], "auth_required");

    // Second attempt after user runs `agy login` must spawn fresh authenticated child and succeed.
    ws.send_json(json!({"type":"session.new","client_req_id":"r-ok","cwd":dir.path()}))
        .await;
    let ready = ws
        .next_matching(|v| v["event"] == "session.ready" && v["client_req_id"] == "r-ok")
        .await;
    assert_eq!(ready["session_id"], "sess-1");
    sup.shutdown().await;
}

#[tokio::test]
async fn test_cold_session_load_preserves_replay_and_set_config_and_perm_ownership() {
    let dir = TempDir::new().unwrap();
    let (addr, _log, sup) = start_test_server(&dir).await;
    let url = format!("ws://{addr}/ws?token={TEST_TOKEN}");
    let (raw_ws, _) = connect_async(&url).await.unwrap();
    let mut ws = WsInbox::new(raw_ws);

    // Cold session load capturing streamed session/update notifications during RPC.
    ws.send_json(json!({"type":"session.load","session_id":"cold-hist","cwd":dir.path()}))
        .await;
    let replay = ws
        .next_matching(|v| v["event"] == "session.replay" && v["session_id"] == "cold-hist")
        .await;
    let evs = replay["events"].as_array().unwrap();
    let combined_text: String = evs
        .iter()
        .filter_map(|e| e.get("text_delta").and_then(Value::as_str))
        .collect();
    assert_eq!(combined_text, "hist-1 hist-2");

    // Invalid model config change must surface bridge.error without mutating model_id locally.
    ws.send_json(json!({"type":"session.config","session_id":"cold-hist","model_family":"invalid-model"}))
        .await;
    let cfg_err = ws
        .next_matching(|v| v["event"] == "bridge.error" && v["session_id"] == "cold-hist")
        .await;
    assert!(cfg_err["message"].as_str().unwrap().contains("Unknown model"));

    // Permission ownership check: reply from another session_id must NOT resolve real session's permission.
    ws.send_json(json!({"type":"session.new","client_req_id":"s2","cwd":dir.path()}))
        .await;
    let s2 = ws
        .next_matching(|v| v["client_req_id"] == "s2")
        .await["session_id"]
        .as_str()
        .unwrap()
        .to_string();
    ws.send_json(json!({"type":"session.prompt","session_id":"cold-hist","text":"ASK_PERM"}))
        .await;
    let perm = ws
        .next_matching(|v| v["event"] == "permission.request" && v["session_id"] == "cold-hist")
        .await;
    let req_id = perm["request_id"].as_str().unwrap().to_string();

    ws.send_json(json!({"type":"permission.reply","session_id":s2,"request_id":req_id,"option_id":"allow"}))
        .await;
    let perm_err = ws
        .next_matching(|v| v["event"] == "bridge.error" && v["session_id"] == s2)
        .await;
    assert_eq!(perm_err["code"], "permission_reply_failed");

    // Original session can still reply and finish cleanly!
    ws.send_json(json!({"type":"permission.reply","session_id":"cold-hist","request_id":req_id,"option_id":"allow"}))
        .await;
    let done = ws
        .next_matching(|v| v["event"] == "turn.done" && v["session_id"] == "cold-hist")
        .await;
    assert_eq!(done["stop_reason"], "end_turn");
    sup.shutdown().await;
}

#[tokio::test]
async fn test_turbo_and_auto_fallback_work_when_upstream_rejects_auto() {
    let dir = TempDir::new().unwrap();
    let (addr, _log, sup) = start_test_server(&dir).await;
    let url = format!("ws://{addr}/ws?token={TEST_TOKEN}");
    let (raw_ws, _) = connect_async(&url).await.unwrap();
    let mut ws = WsInbox::new(raw_ws);

    // 1. Create Session 1 (starts RequestReview), toggle Turbo ON.
    ws.send_json(json!({"type":"session.new","client_req_id":"m1","cwd":dir.path()}))
        .await;
    let s1 = ws
        .next_matching(|v| v["client_req_id"] == "m1")
        .await["session_id"]
        .as_str()
        .unwrap()
        .to_string();

    ws.send_json(json!({"type":"session.config","session_id":s1,"execution_mode":"turbo"}))
        .await;
    // Allow current_mode_update / config RPC to settle, then run ASK_SAFE_AND_RISKY_PERM.
    ws.send_json(json!({"type":"session.prompt","session_id":s1,"text":"ASK_SAFE_AND_RISKY_PERM"}))
        .await;
    let done1 = ws
        .next_matching(|v| v["event"] == "turn.done" && v["session_id"] == s1)
        .await;
    assert_eq!(done1["stop_reason"], "end_turn");
    // Turbo must have produced ZERO bridge.error or permission.request prompts for s1!
    assert!(
        !ws.buf.iter().any(|v| v["event"] == "bridge.error"),
        "Unexpected bridge.error in Turbo: {:?}",
        ws.buf
    );
    assert!(
        !ws.buf.iter().any(|v| v["event"] == "permission.request" && v["session_id"] == s1),
        "Turbo should auto-approve all permissions without prompting"
    );

    // 2. Create Session 2, toggle Auto ON even though upstream agy rejects `auto` mode.
    ws.send_json(json!({"type":"session.new","client_req_id":"m2","cwd":dir.path()}))
        .await;
    let s2 = ws
        .next_matching(|v| v["client_req_id"] == "m2")
        .await["session_id"]
        .as_str()
        .unwrap()
        .to_string();

    ws.send_json(json!({"type":"session.config","session_id":s2,"execution_mode":"auto"}))
        .await;
    ws.send_json(json!({"type":"session.prompt","session_id":s2,"text":"ASK_SAFE_AND_RISKY_PERM"}))
        .await;

    // `ls -la` must be auto-approved; ONLY `rm -rf /tmp/danger` should prompt the user!
    let perm_risky = ws
        .next_matching(|v| v["event"] == "permission.request" && v["session_id"] == s2)
        .await;
    assert!(
        perm_risky["command"].as_str().unwrap_or_default().contains("rm -rf"),
        "Expected risky command prompt after safe ls auto-approved, got: {perm_risky}"
    );
    assert!(
        !ws.buf.iter().any(|v| v["event"] == "bridge.error"),
        "Auto fallback must not surface bridge.error: {:?}",
        ws.buf
    );
    let rid = perm_risky["request_id"].as_str().unwrap().to_string();
    ws.send_json(json!({"type":"permission.reply","session_id":s2,"request_id":rid,"option_id":"allow"}))
        .await;
    let done2 = ws
        .next_matching(|v| v["event"] == "turn.done" && v["session_id"] == s2)
        .await;
    assert_eq!(done2["stop_reason"], "end_turn");

    // 3. Session 1 must STILL be Turbo in /api/status (not overwritten by upstream current_mode_update).
    let (_st, status_body) =
        http_raw_get(addr, "/api/status", Some(&format!("Bearer {TEST_TOKEN}"))).await;
    let status_json: Value = serde_json::from_str(&status_body).unwrap();
    let s1_summary = status_json["active_sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["session_id"] == s1)
        .unwrap();
    assert_eq!(s1_summary["execution_mode"], "turbo");
    sup.shutdown().await;
}

#[tokio::test]
async fn test_skills_api_security_commands_broadcast_and_orchestrator_config() {
    let dir = TempDir::new().unwrap();
    let (addr, log_path, sup) = start_test_server(&dir).await;
    let url = format!("ws://{addr}/ws?token={TEST_TOKEN}");
    let (raw_ws, _) = connect_async(&url).await.unwrap();
    let mut ws = WsInbox::new(raw_ws);

    // 1. Out-of-scope cwd must be rejected with invalid_cwd
    ws.send_json(json!({"type":"session.new","client_req_id":"bad-cwd","cwd":"/etc"}))
        .await;
    let cwd_err = ws
        .next_matching(|v| v["event"] == "bridge.error" && v["code"] == "invalid_cwd")
        .await;
    assert!(cwd_err["message"].as_str().unwrap().contains("outside permitted"));

    // 2. Valid session receives async session.commands broadcast from available_commands_update
    ws.send_json(json!({"type":"session.new","client_req_id":"ok-cwd","cwd":dir.path()}))
        .await;
    let sid = ws
        .next_matching(|v| v["client_req_id"] == "ok-cwd")
        .await["session_id"]
        .as_str()
        .unwrap()
        .to_string();
    let cmds_ev = ws
        .next_matching(|v| v["event"] == "session.commands" && v["session_id"] == sid)
        .await;
    assert!(cmds_ev["commands"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["name"] == "brainstorming"));

    // 3. Cold load emits session.user_message alongside agent_message_chunk
    ws.send_json(json!({"type":"session.load","session_id":"cold-hist","cwd":dir.path()}))
        .await;
    let replay = ws
        .next_matching(|v| v["event"] == "session.replay" && v["session_id"] == "cold-hist")
        .await;
    assert!(replay["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "session.user_message" && e["text"] == "Explain this repo"));

    // 4. Orchestrator model config does NOT send thought_level RPC
    ws.send_json(json!({
        "type":"session.config",
        "session_id":sid,
        "model_family":"gemini-pro-orchestrator",
        "thought_level":"high"
    }))
    .await;
    ws.send_json(json!({"type":"session.prompt","session_id":sid,"text":"ok"}))
        .await;
    let _ = ws
        .next_matching(|v| v["event"] == "turn.done" && v["session_id"] == sid)
        .await;
    let acp_log = fs::read_to_string(&log_path).unwrap_or_default();
    assert!(
        !acp_log.contains("\"configId\": \"thought_level\"")
            && !acp_log.contains("\"configId\":\"thought_level\""),
        "Orchestrator config must omit thought_level RPC, log:\n{acp_log}"
    );

    // 5. Invalid attachment rejected cleanly
    ws.send_json(json!({
        "type":"session.prompt",
        "session_id":sid,
        "text":"bad img",
        "images":[{"mime_type":"image/svg+xml","base64":"AAAA"}]
    }))
    .await;
    let img_err = ws
        .next_matching(|v| v["event"] == "bridge.error" && v["code"] == "invalid_attachment")
        .await;
    assert_eq!(img_err["code"], "invalid_attachment");

    // 6. Unauthorized /api/customizations returns 401; Authorized returns 200
    let (unauth_cust, _) = http_raw_get(addr, "/api/customizations", None).await;
    assert_eq!(unauth_cust, 401);
    let (ok_cust, cust_body) = http_raw_get(
        addr,
        &format!("/api/customizations?cwd={}", dir.path().display()),
        Some(&format!("Bearer {TEST_TOKEN}")),
    )
    .await;
    assert_eq!(ok_cust, 200);
    let parsed: Value = serde_json::from_str(&cust_body).unwrap();
    assert!(parsed.get("skills").is_some());

    sup.shutdown().await;
}
