use crate::models::{ExecutionMode, UsageStats};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum ParsedAgyEvent {
    Init {
        conversation_id: String,
        model: Option<String>,
        permission_mode: Option<String>,
    },
    StepUpdate {
        conversation_id: Option<String>,
        step_index: usize,
        state: String,
        step_type: String,
        text_delta: Option<String>,
        thought_delta: Option<String>,
        tool_name: Option<String>,
        tool_params_json: Option<String>,
        tool_output: Option<String>,
        error_message: Option<String>,
        is_permission_denial: bool,
        duration_seconds: Option<f64>,
        usage: Option<UsageStats>,
    },
    Result {
        conversation_id: Option<String>,
        status: String,
        response: String,
        error: Option<String>,
        duration_seconds: Option<f64>,
        usage: Option<UsageStats>,
        denied_actions: Vec<String>,
    },
    Ignored,
}

pub fn format_user_turn_ndjson(content: &str) -> String {
    let obj = serde_json::json!({
        "event": "user",
        "message": {
            "content": content
        }
    });
    format!("{}\n", obj)
}

fn parse_usage(val: Option<&Value>) -> Option<UsageStats> {
    let u = val?;
    serde_json::from_value::<UsageStats>(u.clone()).ok()
}

pub fn parse_agy_line(line: &str) -> ParsedAgyEvent {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return ParsedAgyEvent::Ignored;
    }
    let Ok(root) = serde_json::from_str::<Value>(trimmed) else {
        return ParsedAgyEvent::Ignored;
    };
    let Some(event_type) = root.get("event").and_then(Value::as_str) else {
        return ParsedAgyEvent::Ignored;
    };

    match event_type {
        "init" => {
            let conv_id = root
                .get("conversation_id")
                .and_then(Value::as_str)
                .or_else(|| {
                    root.get("init")
                        .and_then(|i| i.get("conversation_id"))
                        .and_then(Value::as_str)
                })
                .unwrap_or_default()
                .to_string();
            if conv_id.is_empty() {
                return ParsedAgyEvent::Ignored;
            }
            let init_obj = root.get("init");
            let model = init_obj
                .and_then(|i| i.get("model"))
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let permission_mode = init_obj
                .and_then(|i| i.get("permission_mode"))
                .and_then(Value::as_str)
                .map(ToString::to_string);
            ParsedAgyEvent::Init {
                conversation_id: conv_id,
                model,
                permission_mode,
            }
        }
        "step_update" => {
            let Some(step) = root.get("step_update") else {
                return ParsedAgyEvent::Ignored;
            };
            let conversation_id = step
                .get("conversation_id")
                .and_then(Value::as_str)
                .or_else(|| root.get("conversation_id").and_then(Value::as_str))
                .map(ToString::to_string);
            let step_index = step.get("step_index").and_then(Value::as_u64).unwrap_or(0) as usize;
            let state = step
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("ACTIVE")
                .to_string();
            let step_type = step
                .get("step_type")
                .and_then(Value::as_str)
                .unwrap_or("agent_response")
                .to_string();
            let text_delta = step
                .get("text_delta")
                .or_else(|| step.get("text"))
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let thought_delta = step
                .get("thought_delta")
                .or_else(|| step.get("thinking_delta"))
                .or_else(|| step.get("thought"))
                .and_then(Value::as_str)
                .map(ToString::to_string);

            let tool_info = step.get("tool_info");
            let tool_name = step
                .get("tool_name")
                .and_then(Value::as_str)
                .or_else(|| tool_info.and_then(|t| t.get("name")).and_then(Value::as_str))
                .map(ToString::to_string);
            let tool_params_json = tool_info
                .and_then(|t| t.get("parameters"))
                .map(|p| serde_json::to_string_pretty(p).unwrap_or_else(|_| p.to_string()));
            let tool_output = tool_info
                .and_then(|t| t.get("output").or_else(|| t.get("result")))
                .filter(|v| !v.is_null())
                .map(|v| match v.as_str() {
                    Some(s) => s.to_string(),
                    None => serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()),
                });
            let error_message = tool_info
                .and_then(|t| t.get("error"))
                .and_then(|e| e.get("message").or(Some(e)))
                .and_then(Value::as_str)
                .or_else(|| step.get("error").and_then(Value::as_str))
                .map(ToString::to_string);

            let is_permission_denial = error_message
                .as_deref()
                .map(|msg| {
                    let lower = msg.to_ascii_lowercase();
                    lower.contains("permission check failed") || lower.contains("denied permission")
                })
                .unwrap_or(false);

            let duration_seconds = step.get("duration_seconds").and_then(Value::as_f64);
            let usage = parse_usage(step.get("usage"));

            ParsedAgyEvent::StepUpdate {
                conversation_id,
                step_index,
                state,
                step_type,
                text_delta,
                thought_delta,
                tool_name,
                tool_params_json,
                tool_output,
                error_message,
                is_permission_denial,
                duration_seconds,
                usage,
            }
        }
        "result" => {
            let Some(res) = root.get("result") else {
                return ParsedAgyEvent::Ignored;
            };
            let conversation_id = res
                .get("conversation_id")
                .and_then(Value::as_str)
                .or_else(|| root.get("conversation_id").and_then(Value::as_str))
                .map(ToString::to_string);
            let status = res
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("SUCCESS")
                .to_string();
            let response = res
                .get("response")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let error = res
                .get("error")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let duration_seconds = res.get("duration_seconds").and_then(Value::as_f64);
            let usage = parse_usage(res.get("usage"));
            let denied_actions = res
                .get("denied_actions")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| {
                            item.get("display_name")
                                .or_else(|| item.get("action"))
                                .and_then(Value::as_str)
                                .map(ToString::to_string)
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();

            ParsedAgyEvent::Result {
                conversation_id,
                status,
                response,
                error,
                duration_seconds,
                usage,
                denied_actions,
            }
        }
        _ => ParsedAgyEvent::Ignored,
    }
}

pub fn build_session_args(
    model: &str,
    effort: &str,
    mode: ExecutionMode,
    sandbox: bool,
    remote_control: bool,
    agy_conversation_id: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
    ];
    if !model.trim().is_empty() {
        args.push("--model".to_string());
        args.push(model.trim().to_string());
    }
    if !effort.trim().is_empty() {
        args.push("--effort".to_string());
        args.push(effort.trim().to_string());
    }
    if let Some(conv_id) = agy_conversation_id {
        if !conv_id.trim().is_empty() {
            args.push("--conversation".to_string());
            args.push(conv_id.trim().to_string());
        }
    }
    match mode {
        ExecutionMode::RequestReview => {}
        ExecutionMode::AcceptEdits => {
            args.push("--mode".to_string());
            args.push("accept-edits".to_string());
        }
        ExecutionMode::Plan => {
            args.push("--mode".to_string());
            args.push("plan".to_string());
        }
        ExecutionMode::Turbo => {
            args.push("--dangerously-skip-permissions".to_string());
        }
    }
    if sandbox {
        args.push("--sandbox".to_string());
    }
    if remote_control {
        args.push("--remote-control".to_string());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ExecutionMode;

    #[test]
    fn test_parse_real_spike_ndjson_and_permission_denial() {
        let init_line = r#"{"event":"init","conversation_id":"abac8134","init":{"model":"gemini-4-carbon-low","permission_mode":"request-review"}}"#;
        match parse_agy_line(init_line) {
            ParsedAgyEvent::Init {
                conversation_id,
                model,
                ..
            } => {
                assert_eq!(conversation_id, "abac8134");
                assert_eq!(model.as_deref(), Some("gemini-4-carbon-low"));
            }
            other => panic!("unexpected: {:?}", other),
        }

        let err_step = r#"{"event":"step_update","step_update":{"conversation_id":"abac8134","step_index":2,"state":"ERROR","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"ls -A"},"error":{"type":"TOOL_ERROR","message":"permission check failed for unsandboxed \"ls -A\": user denied permission"}}}}"#;
        match parse_agy_line(err_step) {
            ParsedAgyEvent::StepUpdate {
                is_permission_denial,
                tool_name,
                ..
            } => {
                assert!(is_permission_denial);
                assert_eq!(tool_name.as_deref(), Some("run_command"));
            }
            other => panic!("unexpected: {:?}", other),
        }
    }

    #[test]
    fn test_parse_agy_line_tolerates_non_json_and_unknown_fields() {
        assert!(matches!(parse_agy_line(""), ParsedAgyEvent::Ignored));
        assert!(matches!(
            parse_agy_line("warning: random stderr leak"),
            ParsedAgyEvent::Ignored
        ));
        let future_line = r#"{"event":"step_update","future_root":123,"step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"Hi","new_nested_field":[1,2]}}"#;
        assert!(matches!(
            parse_agy_line(future_line),
            ParsedAgyEvent::StepUpdate { .. }
        ));
    }

    #[test]
    fn test_build_session_args_maps_modes_accurately() {
        let turbo = build_session_args(
            "gemini-4-carbon-high",
            "high",
            ExecutionMode::Turbo,
            false,
            true,
            Some("conv-1"),
        );
        assert!(turbo.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(turbo.contains(&"--remote-control".to_string()));
        assert!(turbo.contains(&"conv-1".to_string()));
    }

    #[test]
    fn test_format_user_turn_ndjson_ends_with_newline() {
        let line = format_user_turn_ndjson("hello\nworld");
        assert!(line.ends_with('\n'));
        let parsed: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(parsed["event"], "user");
        assert_eq!(parsed["message"]["content"], "hello\nworld");
    }

    #[test]
    fn test_extracts_tool_output_from_step_update() {
        let step_with_output = r#"{"event":"step_update","step_update":{"step_index":3,"state":"DONE","step_type":"tool","tool_name":"list_dir","tool_info":{"name":"list_dir","parameters":{"Path":"."},"output":"Cargo.toml\nsrc/"}}}"#;
        match parse_agy_line(step_with_output) {
            ParsedAgyEvent::StepUpdate { tool_output, .. } => {
                assert_eq!(tool_output.as_deref(), Some("Cargo.toml\nsrc/"));
            }
            other => panic!("unexpected: {:?}", other),
        }
    }
}
