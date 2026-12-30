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

fn model_disallows_effort(model: &str) -> bool {
    model.trim().to_ascii_lowercase().contains("orchestrator")
}

fn extract_model_effort_suffix(model: &str) -> Option<&'static str> {
    let lower = model.trim().to_ascii_lowercase();
    for (suffix, effort) in [
        ("-xhigh", "xhigh"),
        ("-medium", "medium"),
        ("-high", "high"),
        ("-low", "low"),
        ("-max", "max"),
    ] {
        if lower.ends_with(suffix) {
            return Some(effort);
        }
    }
    None
}

pub fn build_session_args(
    model: &str,
    effort: &str,
    mode: ExecutionMode,
    sandbox: bool,
    remote_control: bool,
    agy_conversation_id: Option<&str>,
) -> Vec<String> {
    build_session_args_with_context(
        model,
        effort,
        mode,
        sandbox,
        remote_control,
        agy_conversation_id,
        &[],
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_session_args_with_context(
    model: &str,
    effort: &str,
    mode: ExecutionMode,
    sandbox: bool,
    remote_control: bool,
    agy_conversation_id: Option<&str>,
    additional_dirs: &[String],
    agent: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
    ];
    let trimmed_model = model.trim();
    if !trimmed_model.is_empty() {
        args.push("--model".to_string());
        args.push(trimmed_model.to_string());
    }
    let effective_effort = if model_disallows_effort(trimmed_model) {
        None
    } else if let Some(suffix_effort) = extract_model_effort_suffix(trimmed_model) {
        Some(suffix_effort)
    } else {
        let trimmed_effort = effort.trim();
        if trimmed_effort.is_empty() {
            None
        } else {
            Some(trimmed_effort)
        }
    };
    if let Some(eff) = effective_effort {
        args.push("--effort".to_string());
        args.push(eff.to_string());
    }
    if let Some(conv_id) = agy_conversation_id {
        if !conv_id.trim().is_empty() {
            args.push("--conversation".to_string());
            args.push(conv_id.trim().to_string());
        }
    }
    for dir in additional_dirs {
        let clean_dir = dir.trim();
        if !clean_dir.is_empty()
            && !clean_dir.starts_with('-')
            && !clean_dir.chars().any(char::is_control)
        {
            args.push("--add-dir".to_string());
            args.push(clean_dir.to_string());
        }
    }
    if let Some(ag) = agent
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('-') && !s.chars().any(char::is_control))
    {
        args.push("--agent".to_string());
        args.push(ag.to_string());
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

    #[test]
    fn test_build_session_args_syncs_neon_medium_and_omits_orchestrator_effort() {
        let bare_neon_med = build_session_args(
            "gemini-4-neon",
            "medium",
            ExecutionMode::RequestReview,
            false,
            false,
            None,
        );
        let m_idx = bare_neon_med.iter().position(|a| a == "--model").unwrap();
        assert_eq!(bare_neon_med[m_idx + 1], "gemini-4-neon");
        let e_idx = bare_neon_med.iter().position(|a| a == "--effort").unwrap();
        assert_eq!(bare_neon_med[e_idx + 1], "medium");

        // Stale "high" effort must never conflict with explicit "-medium" model ID
        let suffixed_stale = build_session_args(
            "gemini-4-neon-medium",
            "high",
            ExecutionMode::RequestReview,
            false,
            false,
            None,
        );
        let se_idx = suffixed_stale.iter().position(|a| a == "--effort").unwrap();
        assert_eq!(suffixed_stale[se_idx + 1], "medium");

        // Orchestrator models reject any --effort flag on agy CLI
        for orch in ["gemini-pro-orchestrator", "gemini-pro-orchestrator-neon"] {
            let orch_args = build_session_args(
                orch,
                "high",
                ExecutionMode::RequestReview,
                false,
                false,
                None,
            );
            assert!(
                !orch_args.iter().any(|a| a == "--effort"),
                "expected no --effort for orchestrator model {orch}: {orch_args:?}"
            );
        }
    }

    #[test]
    fn test_build_session_args_with_context_includes_add_dir_and_agent() {
        let args = build_session_args_with_context(
            "gemini-4-carbon-high",
            "high",
            ExecutionMode::AcceptEdits,
            false,
            false,
            None,
            &["/tmp/shared-lib".to_string(), "/tmp/docs".to_string()],
            Some("code-reviewer"),
        );
        let add_dirs: Vec<_> = args
            .windows(2)
            .filter(|w| w[0] == "--add-dir")
            .map(|w| w[1].as_str())
            .collect();
        assert_eq!(add_dirs, vec!["/tmp/shared-lib", "/tmp/docs"]);
        let ag_idx = args.iter().position(|a| a == "--agent").unwrap();
        assert_eq!(args[ag_idx + 1], "code-reviewer");
    }
}
