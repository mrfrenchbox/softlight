//! softlight MCP server binary.
//!
//! This is the entry point for the MCP server that connects to a running
//! softlight instance and exposes its functionality via the Model Context Protocol.
//! Implements JSON-RPC 2.0 over stdio (standard MCP transport).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use tracing::{info};

mod protocol;

use protocol::{JsonRpcRequest, JsonRpcResponse, Request, Response, socket_path};

/// MCP server that bridges AI clients to softlight.
struct SoftlightMcpServer {
    /// Connection to softlight (Unix socket).
    connection: Option<UnixStream>,
    /// Request ID counter.
    request_id: u64,
    /// Server capabilities.
    capabilities: Value,
}

impl SoftlightMcpServer {
    fn new() -> Self {
        Self {
            connection: None,
            request_id: 0,
            capabilities: json!({
                "tools": {}
            }),
        }
    }

    fn connect(&mut self) -> Result<()> {
        let path = socket_path();
        info!("Connecting to softlight at {:?}", path);
        let stream = UnixStream::connect(&path)
            .with_context(|| format!("Failed to connect to softlight at {:?}. Is softlight running with MCP enabled?", path))?;
        self.connection = Some(stream);
        info!("Connected to softlight");
        Ok(())
    }

    fn send_to_softlight(&mut self, request: Request) -> Result<Response> {
        let stream = self.connection.as_mut().context("Not connected to softlight")?;

        self.request_id += 1;
        let request_id = self.request_id;

        let json_request = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(request_id)),
            method: "request".to_string(),
            params: Some(serde_json::to_value(request)?),
        };

        let request_bytes = serde_json::to_vec(&json_request)?;
        stream.write_all(&request_bytes)?;
        stream.write_all(b"
")?;
        stream.flush()?;

        // Read response
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        
        let json_response: JsonRpcResponse = serde_json::from_str(&line)?;
        
        if let Some(error) = json_response.error {
            anyhow::bail!("Softlight error: {}", error.message);
        }

        let result = json_response.result.context("No result in response")?;
        let response: Response = serde_json::from_value(result)?;
        Ok(response)
    }

    // Tool implementations
    fn get_show_state(&mut self) -> Result<String> {
        let response = self.send_to_softlight(Request::GetShowState)?;
        match response {
            Response::ShowState { text } => Ok(text),
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn get_scenes(&mut self) -> Result<Value> {
        let response = self.send_to_softlight(Request::GetScenes)?;
        match response {
            Response::Scenes { scenes } => Ok(serde_json::to_value(scenes)?),
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn get_cues(&mut self) -> Result<Value> {
        let response = self.send_to_softlight(Request::GetCues)?;
        match response {
            Response::Cues { cues } => Ok(serde_json::to_value(cues)?),
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn get_fixtures(&mut self) -> Result<Value> {
        let response = self.send_to_softlight(Request::GetFixtures)?;
        match response {
            Response::Fixtures { fixtures } => Ok(serde_json::to_value(fixtures)?),
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn get_surfaces(&mut self) -> Result<Value> {
        let response = self.send_to_softlight(Request::GetSurfaces)?;
        match response {
            Response::Surfaces { surfaces } => Ok(serde_json::to_value(surfaces)?),
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn get_groups(&mut self) -> Result<Value> {
        let response = self.send_to_softlight(Request::GetGroups)?;
        match response {
            Response::Groups { groups } => Ok(serde_json::to_value(groups)?),
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn create_scene(&mut self, name: String, fade: Option<f32>) -> Result<String> {
        let response = self.send_to_softlight(Request::CreateScene { name, fade })?;
        match response {
            Response::SceneAction { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn launch_scene(&mut self, index: usize, fade: Option<f32>) -> Result<String> {
        let response = self.send_to_softlight(Request::LaunchScene { index, fade })?;
        match response {
            Response::SceneAction { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn toggle_cue(&mut self, index: usize) -> Result<String> {
        let response = self.send_to_softlight(Request::ToggleCue { index })?;
        match response {
            Response::CueAction { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn set_master(&mut self, level: f32) -> Result<String> {
        let response = self.send_to_softlight(Request::SetMaster { level })?;
        match response {
            Response::ValueSet { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn set_blackout(&mut self, enabled: bool) -> Result<String> {
        let response = self.send_to_softlight(Request::SetBlackout { enabled })?;
        match response {
            Response::ValueSet { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn set_video_on(&mut self, enabled: bool) -> Result<String> {
        let response = self.send_to_softlight(Request::SetVideoOn { enabled })?;
        match response {
            Response::ValueSet { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn set_tempo(&mut self, bpm: f32) -> Result<String> {
        let response = self.send_to_softlight(Request::SetTempo { bpm })?;
        match response {
            Response::ValueSet { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn tap_tempo(&mut self) -> Result<String> {
        let response = self.send_to_softlight(Request::TapTempo)?;
        match response {
            Response::ValueSet { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn undo(&mut self) -> Result<String> {
        let response = self.send_to_softlight(Request::Undo)?;
        match response {
            Response::HistoryAction { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn redo(&mut self) -> Result<String> {
        let response = self.send_to_softlight(Request::Redo)?;
        match response {
            Response::HistoryAction { success, message } => {
                if success { Ok(message) } else { anyhow::bail!(message) }
            }
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }

    fn get_history(&mut self) -> Result<Value> {
        let response = self.send_to_softlight(Request::GetHistory)?;
        match response {
            Response::History { undo, redo } => Ok(json!({ "undo": undo, "redo": redo })),
            Response::Error { message } => anyhow::bail!(message),
            _ => anyhow::bail!("Unexpected response type"),
        }
    }
}

// MCP Protocol types
#[derive(Debug, Deserialize)]
struct McpRequest {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    params: Option<Value>,
}

#[derive(Debug, Serialize)]
struct McpResponse {
    jsonrpc: String,
    id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<McpError>,
}

#[derive(Debug, Serialize)]
struct McpError {
    code: i32,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
}

impl McpResponse {
    fn success(id: Option<Value>, result: Value) -> Self {
        Self { jsonrpc: "2.0".to_string(), id, result: Some(result), error: None }
    }
    fn error(id: Option<Value>, code: i32, message: String) -> Self {
        Self { jsonrpc: "2.0".to_string(), id, result: None, error: Some(McpError { code, message, data: None }) }
    }
}

// Tool definitions for MCP
fn get_tool_definitions() -> Value {
    json!([
        {
            "name": "get_show_state",
            "description": "Get the current show state as human-readable text",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_scenes",
            "description": "Get the list of scenes in the show",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_cues",
            "description": "Get the list of cues in the show",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_fixtures",
            "description": "Get the list of fixtures (canvas elements) in the show",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_surfaces",
            "description": "Get the list of projection surfaces in the show",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_groups",
            "description": "Get the list of groups in the show",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "create_scene",
            "description": "Create a new scene from the current live state",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "fade": { "type": "number", "minimum": 0 }
                },
                "required": ["name"]
            }
        },
        {
            "name": "launch_scene",
            "description": "Launch a scene by its index in the scene list",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "index": { "type": "integer", "minimum": 0 },
                    "fade": { "type": "number", "minimum": 0 }
                },
                "required": ["index"]
            }
        },
        {
            "name": "toggle_cue",
            "description": "Start or stop a cue by its index",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "index": { "type": "integer", "minimum": 0 }
                },
                "required": ["index"]
            }
        },
        {
            "name": "set_master",
            "description": "Set the master intensity level (0.0 to 1.0)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "level": { "type": "number", "minimum": 0, "maximum": 1 }
                },
                "required": ["level"]
            }
        },
        {
            "name": "set_blackout",
            "description": "Trigger or release the emergency blackout (highest priority)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "enabled": { "type": "boolean" }
                },
                "required": ["enabled"]
            }
        },
        {
            "name": "set_video_on",
            "description": "Enable or disable video output to screens",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "enabled": { "type": "boolean" }
                },
                "required": ["enabled"]
            }
        },
        {
            "name": "set_tempo",
            "description": "Set the tempo in beats per minute",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "bpm": { "type": "number", "minimum": 20, "maximum": 300 }
                },
                "required": ["bpm"]
            }
        },
        {
            "name": "tap_tempo",
            "description": "Tap the tempo (call repeatedly on beat)",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "undo",
            "description": "Undo the last change (all changes are undoable)",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "redo",
            "description": "Redo the last undone change",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_history",
            "description": "Get the list of available undo and redo steps",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

fn main() -> Result<()> {
    // Initialize logging to stderr
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();

    let mut server = SoftlightMcpServer::new();
    server.connect()?;

    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut stdout = std::io::stdout();
    let mut line = String::new();

    info!("MCP server started, waiting for requests on stdin");

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            break; // EOF
        }

        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let request: McpRequest = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(e) => {
                let resp = McpResponse::error(None, -32700, format!("Parse error: {}", e));
                writeln!(stdout, "{}", serde_json::to_string(&resp)?)?;
                stdout.flush()?;
                continue;
            }
        };

        let response = handle_mcp_request(&mut server, request);
        writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
        stdout.flush()?;
    }

    info!("MCP server shutting down");
    Ok(())
}

fn handle_mcp_request(server: &mut SoftlightMcpServer, request: McpRequest) -> McpResponse {
    let id = request.id.clone();
    
    if request.jsonrpc != "2.0" {
        return McpResponse::error(id, -32600, "Invalid JSON-RPC version".to_string());
    }

    let result = match request.method.as_str() {
        "initialize" => {
            let params = request.params.unwrap_or(json!({}));
            let _client_info = params.get("clientInfo");
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "softlight-mcp",
                    "version": "0.1.0"
                },
                "instructions": "MCP server for softlight lighting control software. Allows AI to read show state and send commands (create scenes, launch scenes, toggle cues, set master/blackout/tempo, undo/redo). Emergency blackout has highest priority. All changes are undoable."
            })
        }
        "tools/list" => {
            json!({ "tools": get_tool_definitions() })
        }
        "tools/call" => {
            let params = request.params.unwrap_or(json!({}));
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
            
            let result = match tool_name {
                "get_show_state" => server.get_show_state().map(|s| json!({ "content": [{ "type": "text", "text": s }] })),
                "get_scenes" => server.get_scenes().map(|s| json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&s).unwrap_or_default() }] })),
                "get_cues" => server.get_cues().map(|s| json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&s).unwrap_or_default() }] })),
                "get_fixtures" => server.get_fixtures().map(|s| json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&s).unwrap_or_default() }] })),
                "get_surfaces" => server.get_surfaces().map(|s| json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&s).unwrap_or_default() }] })),
                "get_groups" => server.get_groups().map(|s| json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&s).unwrap_or_default() }] })),
                "create_scene" => {
                    let name = arguments.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let fade = arguments.get("fade").and_then(|v| v.as_f64()).map(|v| v as f32);
                    server.create_scene(name, fade).map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "launch_scene" => {
                    let index = arguments.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let fade = arguments.get("fade").and_then(|v| v.as_f64()).map(|v| v as f32);
                    server.launch_scene(index, fade).map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "toggle_cue" => {
                    let index = arguments.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    server.toggle_cue(index).map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "set_master" => {
                    let level = arguments.get("level").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                    server.set_master(level).map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "set_blackout" => {
                    let enabled = arguments.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                    server.set_blackout(enabled).map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "set_video_on" => {
                    let enabled = arguments.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                    server.set_video_on(enabled).map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "set_tempo" => {
                    let bpm = arguments.get("bpm").and_then(|v| v.as_f64()).unwrap_or(120.0) as f32;
                    server.set_tempo(bpm).map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "tap_tempo" => {
                    server.tap_tempo().map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "undo" => {
                    server.undo().map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "redo" => {
                    server.redo().map(|s| json!({ "content": [{ "type": "text", "text": s }] }))
                }
                "get_history" => {
                    server.get_history().map(|s| json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&s).unwrap_or_default() }] }))
                }
                _ => Err(anyhow::anyhow!("Unknown tool: {}", tool_name)),
            };
            
            match result {
                Ok(v) => v,
                Err(e) => return McpResponse::error(id, -32603, e.to_string()),
            }
        }
        "resources/list" => {
            json!({ "resources": [] })
        }
        "prompts/list" => {
            json!({ "prompts": [] })
        }
        _ => return McpResponse::error(id, -32601, format!("Method not found: {}", request.method)),
    };

    McpResponse::success(id, result)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_response_success() {
        let resp = McpResponse::success(Some(serde_json::json!(1)), serde_json::json!({"test": "value"}));
        assert_eq!(resp.jsonrpc, "2.0");
        assert_eq!(resp.id, Some(serde_json::json!(1)));
        assert!(resp.result.is_some());
        assert!(resp.error.is_none());
    }

    #[test]
    fn mcp_response_error() {
        let resp = McpResponse::error(Some(serde_json::json!(1)), -32600, "Invalid request".to_string());
        assert_eq!(resp.jsonrpc, "2.0");
        assert_eq!(resp.id, Some(serde_json::json!(1)));
        assert!(resp.result.is_none());
        assert!(resp.error.is_some());
        assert_eq!(resp.error.unwrap().code, -32600);
    }

    #[test]
    fn get_tool_definitions_not_empty() {
        let tools = get_tool_definitions();
        assert!(tools.is_array());
        let tools_arr = tools.as_array().unwrap();
        assert!(!tools_arr.is_empty());
        // Check we have the expected tools
        let tool_names: Vec<&str> = tools_arr.iter()
            .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
            .collect();
        assert!(tool_names.contains(&"get_show_state"));
        assert!(tool_names.contains(&"get_scenes"));
        assert!(tool_names.contains(&"create_scene"));
        assert!(tool_names.contains(&"launch_scene"));
        assert!(tool_names.contains(&"set_blackout"));
        assert!(tool_names.contains(&"undo"));
    }

    #[test]
    fn tool_definitions_have_required_fields() {
        let tools = get_tool_definitions();
        let tools_arr = tools.as_array().unwrap();
        for tool in tools_arr {
            assert!(tool.get("name").is_some(), "Tool missing name");
            assert!(tool.get("description").is_some(), "Tool missing description");
            assert!(tool.get("inputSchema").is_some(), "Tool missing inputSchema");
        }
    }
}
