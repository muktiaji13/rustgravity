use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_TURN_BUFFER_EVENTS: usize = 2000;
pub const DEFAULT_CONTEXT_LIMIT: u64 = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    RequestReview,
    AcceptEdits,
    Auto,
    Plan,
    Turbo,
}

impl ExecutionMode {
    pub fn to_acp_mode_id(self) -> &'static str {
        match self {
            ExecutionMode::RequestReview | ExecutionMode::Turbo => "default",
            ExecutionMode::AcceptEdits => "accept-edits",
            ExecutionMode::Auto => "auto",
            ExecutionMode::Plan => "plan",
        }
    }

    pub fn from_acp_mode_id(id: &str, current: ExecutionMode, bridge_managed_auto: bool) -> Self {
        if current == ExecutionMode::Turbo {
            return ExecutionMode::Turbo;
        }
        if current == ExecutionMode::Auto
            && bridge_managed_auto
            && matches!(id, "default" | "accept-edits")
        {
            return ExecutionMode::Auto;
        }
        match id {
            "accept-edits" => ExecutionMode::AcceptEdits,
            "plan" => ExecutionMode::Plan,
            "auto" => ExecutionMode::Auto,
            _ => ExecutionMode::RequestReview,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Idle,
    Running,
    WaitingPermission,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionOptionDto {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingPermission {
    pub request_id: String,
    pub session_id: String,
    pub title: String,
    pub description: String,
    pub tool_name: Option<String>,
    pub command: Option<String>,
    pub options: Vec<PermissionOptionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlashCommandDto {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistStepDto {
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event")]
pub enum BridgeEvent {
    #[serde(rename = "session.ready")]
    SessionReady {
        session_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        client_req_id: Option<String>,
        cwd: String,
        model_id: String,
        thought_level: String,
        execution_mode: ExecutionMode,
        status: SessionStatus,
        commands: Vec<SlashCommandDto>,
    },
    #[serde(rename = "session.replay")]
    SessionReplay {
        session_id: String,
        events: Vec<BridgeEvent>,
        pending_permissions: Vec<PendingPermission>,
    },
    #[serde(rename = "session.commands")]
    SessionCommands {
        session_id: String,
        commands: Vec<SlashCommandDto>,
    },
    #[serde(rename = "session.user_message")]
    UserHistory {
        session_id: String,
        turn_id: String,
        text: String,
    },
    #[serde(rename = "steps.update")]
    StepsUpdate {
        session_id: String,
        turn_id: String,
        steps: Vec<ChecklistStepDto>,
    },
    #[serde(rename = "step.delta")]
    StepDelta {
        session_id: String,
        turn_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        text_delta: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        thought_delta: Option<String>,
    },
    #[serde(rename = "step.tool")]
    StepTool {
        session_id: String,
        turn_id: String,
        tool_call_id: String,
        title: String,
        kind: String,
        status: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        raw_input: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        content: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        raw_output: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },
    #[serde(rename = "permission.request")]
    PermissionRequest(PendingPermission),
    #[serde(rename = "usage.update")]
    UsageUpdate {
        session_id: String,
        used_tokens: u64,
        context_limit: u64,
    },
    #[serde(rename = "turn.done")]
    TurnDone {
        session_id: String,
        turn_id: String,
        stop_reason: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        input_tokens: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        output_tokens: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        elapsed_ms: Option<u64>,
    },
    #[serde(rename = "bridge.error")]
    BridgeError {
        #[serde(skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
        code: String,
        message: String,
        recoverable: bool,
    },
}

#[derive(Debug, Clone)]
pub struct SequencedEvent {
    pub seq: u64,
    pub event: BridgeEvent,
}

#[derive(Debug, Clone)]
pub struct LiveSession {
    pub session_id: String,
    pub cwd: String,
    pub title: String,
    pub status: SessionStatus,
    pub model_id: String,
    pub thought_level: String,
    pub execution_mode: ExecutionMode,
    pub available_modes: HashSet<String>,
    pub bridge_managed_auto: bool,
    pub used_tokens: u64,
    pub context_limit: u64,
    pub active_turn_id: Option<String>,
    pub turn_started_ms: Option<u64>,
    pub tool_started_ms: HashMap<String, u64>,
    pub commands: Vec<SlashCommandDto>,
    pub pending_permissions: HashMap<String, PendingPermission>,
    pub turn_buffer: VecDeque<SequencedEvent>,
    next_seq: u64,
}

impl LiveSession {
    pub fn new(session_id: String, cwd: String) -> Self {
        let title = std::path::Path::new(&cwd)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("New Session")
            .to_string();
        Self {
            session_id,
            cwd,
            title,
            status: SessionStatus::Idle,
            model_id: "gemini-4-neon-high".to_string(),
            thought_level: "high".to_string(),
            execution_mode: ExecutionMode::RequestReview,
            available_modes: HashSet::new(),
            bridge_managed_auto: false,
            used_tokens: 0,
            context_limit: DEFAULT_CONTEXT_LIMIT,
            active_turn_id: None,
            turn_started_ms: None,
            tool_started_ms: HashMap::new(),
            commands: Vec::new(),
            pending_permissions: HashMap::new(),
            turn_buffer: VecDeque::new(),
            next_seq: 0,
        }
    }

    pub fn push_turn_event(&mut self, event: BridgeEvent) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.turn_buffer.push_back(SequencedEvent { seq, event });
        while self.turn_buffer.len() > MAX_TURN_BUFFER_EVENTS {
            self.turn_buffer.pop_front();
        }
        seq
    }

    pub fn earliest_seq(&self) -> Option<u64> {
        self.turn_buffer.front().map(|e| e.seq)
    }

    pub fn buffered_events(&self) -> Vec<BridgeEvent> {
        self.turn_buffer.iter().map(|e| e.event.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_turn_buffer_evicts_oldest_beyond_2000() {
        let mut s = LiveSession::new("sess-1".into(), "/tmp".into());
        for i in 0..2050 {
            s.push_turn_event(BridgeEvent::StepDelta {
                session_id: "sess-1".into(),
                turn_id: "t1".into(),
                text_delta: Some(format!("chunk-{i}")),
                thought_delta: None,
            });
        }
        assert_eq!(s.turn_buffer.len(), MAX_TURN_BUFFER_EVENTS);
        assert_eq!(s.earliest_seq(), Some(50));
    }
}
