use std::io::{self, BufRead, Write};

use cc_core::prompt::{SkillInstruction, generate_offline};
use cc_core::scanner::canonical_project_path;
use cc_core::skills::resolve_skills;
use cc_core::store::Database;
use cc_core::{CcError, CcResult, GenerateRequest, SkillRecord};
use serde_json::{json, Value};

pub const PROTOCOL_VERSION: &str = "2025-06-18";
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

enum ReadLine {
    Eof,
    Line(Vec<u8>),
    TooLong,
}

pub fn serve<R: BufRead, W: Write>(
    mut reader: R,
    writer: &mut W,
    database: &Database,
) -> io::Result<()> {
    loop {
        match read_limited_line(&mut reader, MAX_LINE_BYTES)? {
            ReadLine::Eof => return Ok(()),
            ReadLine::TooLong => {
                write_json(
                    writer,
                    &error_response(Value::Null, -32700, "JSON-RPC line exceeds 1 MiB"),
                )?;
            }
            ReadLine::Line(line) => {
                let line = match std::str::from_utf8(&line) {
                    Ok(line) => line.trim(),
                    Err(_) => {
                        write_json(
                            writer,
                            &error_response(Value::Null, -32700, "JSON-RPC line is not UTF-8"),
                        )?;
                        continue;
                    }
                };
                if line.is_empty() {
                    continue;
                }
                let request: Value = match serde_json::from_str(line) {
                    Ok(value) => value,
                    Err(_) => {
                        write_json(
                            writer,
                            &error_response(Value::Null, -32700, "Parse error"),
                        )?;
                        continue;
                    }
                };
                if let Some(response) = handle_message(request, database) {
                    write_json(writer, &response)?;
                }
            }
        }
    }
}

fn read_limited_line<R: BufRead>(reader: &mut R, limit: usize) -> io::Result<ReadLine> {
    let mut output = Vec::new();
    let mut saw_any = false;
    let mut overflow = false;
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(if !saw_any {
                ReadLine::Eof
            } else if overflow {
                ReadLine::TooLong
            } else {
                ReadLine::Line(output)
            });
        }
        saw_any = true;
        let newline = buffer.iter().position(|byte| *byte == b'\n');
        let take = newline.map(|index| index + 1).unwrap_or(buffer.len());
        if !overflow {
            if output.len().saturating_add(take) > limit {
                overflow = true;
                output.clear();
            } else {
                output.extend_from_slice(&buffer[..take]);
            }
        }
        reader.consume(take);
        if newline.is_some() {
            return Ok(if overflow {
                ReadLine::TooLong
            } else {
                ReadLine::Line(output)
            });
        }
    }
}

fn handle_message(message: Value, database: &Database) -> Option<Value> {
    let object = match message.as_object() {
        Some(object) => object,
        None => {
            return Some(error_response(
                Value::Null,
                -32600,
                "Invalid Request: a single JSON-RPC object is required",
            ));
        }
    };
    let id = object.get("id").cloned();
    let method = match object.get("method").and_then(Value::as_str) {
        Some(method) => method,
        None => {
            return id.map(|id| error_response(id, -32600, "Invalid Request: method must be a string"));
        }
    };
    let params = object.get("params").cloned().unwrap_or_else(|| json!({}));
    if id.is_none() {
        return None;
    }
    let id = id.unwrap_or(Value::Null);
    let response = match method {
        "initialize" => match initialize_result(&params) {
            Ok(result) => success_response(id, result),
            Err(message) => error_response(id, -32602, &message),
        },
        "ping" => success_response(id, json!({})),
        "tools/list" => success_response(id, json!({"tools": tool_definitions()})),
        "tools/call" => match call_tool(&params, database) {
            Ok(result) => success_response(id, result),
            Err(ToolCallError::Protocol(message)) => error_response(id, -32602, &message),
            Err(ToolCallError::Tool(code, message)) => success_response(
                id,
                json!({
                    "content": [{
                        "type": "text",
                        "text": json!({"error": {"code": code, "message": message}}).to_string()
                    }],
                    "isError": true
                }),
            ),
        },
        _ => error_response(id, -32601, "Method not found"),
    };
    Some(response)
}

fn initialize_result(params: &Value) -> Result<Value, String> {
    if !params.is_object() {
        return Err("initialize params must be an object".into());
    }
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(PROTOCOL_VERSION);
    let negotiated = if requested == PROTOCOL_VERSION {
        requested
    } else {
        PROTOCOL_VERSION
    };
    Ok(json!({
        "protocolVersion": negotiated,
        "capabilities": {
            "tools": {"listChanged": false}
        },
        "serverInfo": {
            "name": "CodeCauldron",
            "version": env!("CARGO_PKG_VERSION")
        },
        "instructions": "Read-only registered project snapshots and offline six-section prompt completion. No file writes, command execution, key access, or network model calls."
    }))
}

fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "read_project_context",
            "description": "Read the latest committed, redacted context card for a project already registered in CodeCauldron.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "projectPath": {
                        "type": "string",
                        "description": "Canonical project path already registered in CodeCauldron."
                    }
                },
                "required": ["projectPath"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "complete_prompt",
            "description": "Turn a short coding request into a deterministic offline six-section prompt using one registered project's committed snapshot and selected recipes. No paid model is called.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "originalRequest": {"type": "string", "minLength": 1, "maxLength": 20000},
                    "projectPath": {"type": "string"},
                    "heat": {"type": "string", "enum": ["quick", "standard", "deep"], "default": "standard"},
                    "skillIds": {
                        "type": "array",
                        "items": {"type": "string"},
                        "maxItems": 50,
                        "description": "Skill IDs or exact skill names; manual selections precede automatic matches."
                    },
                    "topK": {"type": "integer", "minimum": 1, "maximum": 100, "default": 8}
                },
                "required": ["originalRequest", "projectPath"],
                "additionalProperties": false
            }
        }),
    ]
}

enum ToolCallError {
    Protocol(String),
    Tool(&'static str, String),
}

fn call_tool(params: &Value, database: &Database) -> Result<Value, ToolCallError> {
    let object = params
        .as_object()
        .ok_or_else(|| ToolCallError::Protocol("tools/call params must be an object".into()))?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolCallError::Protocol("tools/call name must be a string".into()))?;
    let arguments = object
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !arguments.is_object() {
        return Err(ToolCallError::Protocol(
            "tools/call arguments must be an object".into(),
        ));
    }
    match name {
        "read_project_context" => read_project_context(&arguments, database),
        "complete_prompt" => complete_prompt(&arguments, database),
        _ => Err(ToolCallError::Protocol(format!("Unknown tool: {name}"))),
    }
}

fn read_project_context(arguments: &Value, database: &Database) -> Result<Value, ToolCallError> {
    let project_path = required_string(arguments, "projectPath")?;
    let project = registered_project(project_path, database)?;
    let snapshot = database
        .get_latest_context(&project.id)
        .map_err(|error| ToolCallError::Tool("CONTEXT_READ_FAILED", error.message))?
        .ok_or_else(|| {
            ToolCallError::Tool("NO_CONTEXT", "The project has no committed context snapshot".into())
        })?;
    let text = serde_json::to_string(&snapshot)
        .map_err(|error| ToolCallError::Tool("SERIALIZE_FAILED", error.to_string()))?;
    Ok(tool_text(text, false))
}

fn complete_prompt(arguments: &Value, database: &Database) -> Result<Value, ToolCallError> {
    let original_request = required_string(arguments, "originalRequest")?.trim().to_string();
    if original_request.is_empty() || original_request.chars().count() > 20_000 {
        return Err(ToolCallError::Protocol(
            "originalRequest must contain 1 to 20000 characters".into(),
        ));
    }
    let project_path = required_string(arguments, "projectPath")?;
    let heat = arguments
        .get("heat")
        .and_then(Value::as_str)
        .unwrap_or("standard")
        .to_string();
    if !matches!(heat.as_str(), "quick" | "standard" | "deep") {
        return Err(ToolCallError::Protocol(
            "heat must be quick, standard, or deep".into(),
        ));
    }
    let top_k = arguments
        .get("topK")
        .and_then(Value::as_u64)
        .unwrap_or(8);
    if !(1..=100).contains(&top_k) {
        return Err(ToolCallError::Protocol(
            "topK must be between 1 and 100".into(),
        ));
    }
    let requested_skills = match arguments.get("skillIds") {
        None => Vec::new(),
        Some(Value::Array(items)) if items.len() <= 50 => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(ToString::to_string)
                    .ok_or_else(|| ToolCallError::Protocol("skillIds must contain strings".into()))
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => {
            return Err(ToolCallError::Protocol(
                "skillIds must be an array with at most 50 strings".into(),
            ));
        }
    };
    let project = registered_project(project_path, database)?;
    let snapshot = database
        .get_latest_context(&project.id)
        .map_err(|error| ToolCallError::Tool("CONTEXT_READ_FAILED", error.message))?
        .ok_or_else(|| {
            ToolCallError::Tool("NO_CONTEXT", "The project has no committed context snapshot".into())
        })?;
    let files = database
        .load_indexed_files(&project.id)
        .map_err(|error| ToolCallError::Tool("INDEX_READ_FAILED", error.message))?;
    let skills = database
        .list_skills()
        .map_err(|error| ToolCallError::Tool("SKILL_READ_FAILED", error.message))?;
    let manual_ids = match_skill_ids(&requested_skills, &skills);
    let (resolved, skill_notes) = resolve_skills(&original_request, &manual_ids, &skills);
    let skill_instructions = resolved
        .iter()
        .map(|skill| SkillInstruction {
            id: skill.id.clone(),
            name: skill.name.clone(),
            instruction: skill.instruction.clone(),
        })
        .collect::<Vec<_>>();
    let request = GenerateRequest {
        original_request,
        project_path: project.canonical_path,
        heat,
        skill_ids: manual_ids,
        excluded_skill_ids: Vec::new(),
        provider_id: None,
        top_k: top_k as usize,
        locked_sections: Vec::new(),
        edited_sections: Default::default(),
    };
    let mut result = generate_offline(&request, &snapshot.card, &files, &skill_instructions);
    result.warnings.extend(skill_notes);
    result.generation_id.clear();
    let text = serde_json::to_string(&result)
        .map_err(|error| ToolCallError::Tool("SERIALIZE_FAILED", error.to_string()))?;
    Ok(tool_text(text, false))
}

fn registered_project(
    project_path: &str,
    database: &Database,
) -> Result<cc_core::ProjectSummary, ToolCallError> {
    let canonical = canonical_project_path(project_path).map_err(|error| {
        ToolCallError::Tool("PROJECT_NOT_REGISTERED", error.message)
    })?;
    database
        .get_project_by_path(&canonical.to_string_lossy())
        .map_err(|error| ToolCallError::Tool("PROJECT_LOOKUP_FAILED", error.message))?
        .ok_or_else(|| {
            ToolCallError::Tool(
                "PROJECT_NOT_REGISTERED",
                "Only projects already registered in CodeCauldron can be read".into(),
            )
        })
}

fn match_skill_ids(requested: &[String], skills: &[SkillRecord]) -> Vec<String> {
    requested
        .iter()
        .map(|value| {
            skills
                .iter()
                .find(|skill| skill.id == *value || skill.name == *value)
                .map(|skill| skill.id.clone())
                .unwrap_or_else(|| value.clone())
        })
        .collect()
}

fn required_string<'a>(arguments: &'a Value, key: &str) -> Result<&'a str, ToolCallError> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ToolCallError::Protocol(format!("{key} must be a non-empty string")))
}

fn tool_text(text: String, is_error: bool) -> Value {
    json!({
        "content": [{"type": "text", "text": text}],
        "isError": is_error
    })
}

fn success_response(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message}
    })
}

fn write_json<W: Write>(writer: &mut W, value: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, value).map_err(io::Error::other)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

pub fn open_database(path: &std::path::Path) -> CcResult<Database> {
    Database::open_read_only(path).map_err(|error| {
        CcError::new(
            "MCP_DATABASE_UNAVAILABLE",
            format!("无法只读打开 CodeCauldron 数据库：{}", error.message),
        )
    })
}

pub fn run_stdio() -> i32 {
    let path = match cc_core::paths::database_path() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("{}: {}", error.code, error.message);
            return 2;
        }
    };
    let database = match open_database(&path) {
        Ok(database) => database,
        Err(error) => {
            eprintln!("{}: {}", error.code, error.message);
            return 2;
        }
    };
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    match serve(&mut input, &mut output, &database) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("MCP_STDIO_ERROR: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Cursor;

    fn initialized_database() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let directory = tempfile::tempdir().expect("tempdir");
        let project = directory.path().join("project");
        fs::create_dir_all(project.join("src")).expect("mkdir");
        fs::write(
            project.join("package.json"),
            r#"{"name":"fixture","dependencies":{"react":"19.0.0"},"scripts":{"build":"npm run build","test":"npm test"}}"#,
        )
        .expect("package");
        fs::write(
            project.join("src").join("LoginPage.tsx"),
            "export function LoginPage() { return <main>Login</main>; }\n",
        )
        .expect("login");
        let database_path = directory.path().join("cc.db");
        {
            let mut database = Database::open(&database_path).expect("db");
            let canonical = canonical_project_path(&project.to_string_lossy())
                .expect("canonical")
                .to_string_lossy()
                .to_string();
            let summary = database.register_project(&canonical, "fixture").expect("register");
            database.refresh_project(&summary.id).expect("refresh");
        }
        (directory, database_path, project)
    }

    fn send_lines(database: &Database, input: &str) -> Vec<Value> {
        let mut output = Vec::new();
        serve(Cursor::new(input.as_bytes()), &mut output, database).expect("serve");
        String::from_utf8(output)
            .expect("utf8")
            .lines()
            .map(|line| serde_json::from_str(line).expect("json"))
            .collect()
    }

    #[test]
    fn initialize_ping_and_tools_list_follow_json_rpc() {
        let (_directory, database_path, _project) = initialized_database();
        let database = open_database(&database_path).expect("readonly");
        let responses = send_lines(
            &database,
            concat!(
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n",
                "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n",
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/list\"}\n"
            ),
        );
        assert_eq!(responses.len(), 3);
        assert_eq!(responses[0]["result"]["protocolVersion"], PROTOCOL_VERSION);
        let tools = responses[2]["result"]["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], "read_project_context");
        assert_eq!(tools[1]["name"], "complete_prompt");
    }

    #[test]
    fn registered_project_context_and_prompt_are_available() {
        let (_directory, database_path, project) = initialized_database();
        let database = open_database(&database_path).expect("readonly");
        let path_json = serde_json::to_string(&project.to_string_lossy().to_string()).expect("path");
        let read_request = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"read_project_context\",\"arguments\":{{\"projectPath\":{path_json}}}}}}}\n"
        );
        let complete_request = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{{\"name\":\"complete_prompt\",\"arguments\":{{\"originalRequest\":\"美化登录页\",\"projectPath\":{path_json},\"heat\":\"standard\",\"topK\":8}}}}}}\n"
        );
        let responses = send_lines(&database, &(read_request + &complete_request));
        assert_eq!(responses[0]["result"]["isError"], false);
        let context_text = responses[0]["result"]["content"][0]["text"]
            .as_str()
            .expect("context text");
        let context: Value = serde_json::from_str(context_text).expect("context json");
        assert_eq!(context["card"]["techStack"]["framework"], "React");

        let prompt_text = responses[1]["result"]["content"][0]["text"]
            .as_str()
            .expect("prompt text");
        let prompt: Value = serde_json::from_str(prompt_text).expect("prompt json");
        assert_eq!(prompt["sections"].as_array().expect("sections").len(), 6);
        assert_eq!(prompt["usage"]["kind"], "offline");
        assert!(prompt["prompt"].as_str().expect("prompt").contains("LoginPage.tsx"));
    }

    #[test]
    fn unregistered_project_returns_a_tool_error_without_reading_files() {
        let (_directory, database_path, _project) = initialized_database();
        let database = open_database(&database_path).expect("readonly");
        let other = tempfile::tempdir().expect("other");
        let other_json =
            serde_json::to_string(&other.path().to_string_lossy().to_string()).expect("json");
        let input = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"read_project_context\",\"arguments\":{{\"projectPath\":{other_json}}}}}}}\n"
        );
        let responses = send_lines(&database, &input);
        assert_eq!(responses[0]["result"]["isError"], true);
        let text = responses[0]["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        assert!(text.contains("PROJECT_NOT_REGISTERED"));
    }

    #[test]
    fn protocol_errors_do_not_end_the_server() {
        let (_directory, database_path, _project) = initialized_database();
        let database = open_database(&database_path).expect("readonly");
        let responses = send_lines(
            &database,
            "not-json\n{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"missing\"}\n{\"jsonrpc\":\"2.0\",\"id\":10,\"method\":\"ping\"}\n",
        );
        assert_eq!(responses.len(), 3);
        assert_eq!(responses[0]["error"]["code"], -32700);
        assert_eq!(responses[1]["error"]["code"], -32601);
        assert_eq!(responses[2]["result"], json!({}));
    }

    #[test]
    fn oversized_line_is_rejected_without_panicking() {
        let (_directory, database_path, _project) = initialized_database();
        let database = open_database(&database_path).expect("readonly");
        let mut input = vec![b'x'; MAX_LINE_BYTES + 16];
        input.push(b'\n');
        input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n");
        let mut output = Vec::new();
        serve(Cursor::new(input), &mut output, &database).expect("serve");
        let lines = String::from_utf8(output).expect("utf8");
        let responses = lines
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).expect("json"))
            .collect::<Vec<_>>();
        assert_eq!(responses[0]["error"]["code"], -32700);
        assert_eq!(responses[1]["result"], json!({}));
    }

    #[test]
    fn oversized_read_is_impossible_via_public_api_shape() {
        let (_directory, database_path, _project) = initialized_database();
        let database = open_database(&database_path).expect("readonly");
        let responses = send_lines(
            &database,
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"complete_prompt\",\"arguments\":{\"originalRequest\":\"x\",\"projectPath\":\"relative\"}}}\n",
        );
        assert_eq!(responses[0]["result"]["isError"], true);
    }

    #[test]
    fn read_line_enforces_limit_before_newline() {
        let data = vec![b'a'; 16];
        let mut cursor = Cursor::new(data);
        assert!(matches!(
            read_limited_line(&mut cursor, 8).expect("read"),
            ReadLine::TooLong
        ));
    }
}
