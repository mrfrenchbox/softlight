//! Protocol for communication between the MCP server and softlight.
//!
//! The MCP server connects to softlight via a Unix domain socket (or named pipe on Windows)
//! and sends commands / receives state updates using JSON-RPC over the socket.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The address of the softlight control socket.
/// On Linux/macOS: Unix domain socket at $XDG_RUNTIME_DIR/softlight.sock or /tmp/softlight.sock
/// On Windows: named pipe \\.\pipe\softlight
pub fn socket_path() -> std::path::PathBuf {
    if cfg!(windows) {
        std::path::PathBuf::from(r"\\.\pipe\softlight")
    } else {
        std::env::var("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"))
            .join("softlight.sock")
    }
}

/// A request from the MCP server to softlight.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// Get the current show state as text.
    GetShowState,
    /// Get the list of scenes.
    GetScenes,
    /// Get the list of cues.
    GetCues,
    /// Get the list of fixtures (canvas elements).
    GetFixtures,
    /// Get the list of surfaces.
    GetSurfaces,
    /// Get the list of groups.
    GetGroups,
    /// Get the current tempo (BPM).
    GetTempo,
    /// Get the master level.
    GetMaster,
    /// Get the blackout state.
    GetBlackout,
    /// Get the video_on state.
    GetVideoOn,
    /// Create a new scene from the current live state.
    CreateScene { name: String, fade: Option<f32> },
    /// Update an existing scene with the current live state.
    UpdateScene { index: usize },
    /// Launch a scene by index.
    LaunchScene { index: usize, fade: Option<f32> },
    /// Go to the next scene in the conductor.
    GoNextScene,
    /// Stop the current scene (fade to black).
    StopScene { fade: Option<f32> },
    /// Toggle a cue by index.
    ToggleCue { index: usize },
    /// Set the master level (0.0 to 1.0).
    SetMaster { level: f32 },
    /// Trigger or release the emergency blackout.
    SetBlackout { enabled: bool },
    /// Enable or disable video output.
    SetVideoOn { enabled: bool },
    /// Set the tempo (BPM).
    SetTempo { bpm: f32 },
    /// Tap tempo.
    TapTempo,
    /// Set a fixture attribute value.
    SetFixtureValue {
        fixture_index: usize,
        attribute: String,
        value: Option<f32>,
    },
    /// Set a surface media.
    SetSurfaceMedia {
        surface_index: usize,
        media_index: Option<usize>,
    },
    /// Undo the last change.
    Undo,
    /// Redo the last undone change.
    Redo,
    /// Get the undo/redo history.
    GetHistory,
    /// Subscribe to show state changes (server-sent events).
    Subscribe,
    /// Unsubscribe from show state changes.
    Unsubscribe,
}

/// A response from softlight to the MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    /// Show state as human-readable text.
    ShowState { text: String },
    /// List of scenes.
    Scenes { scenes: Vec<SceneInfo> },
    /// List of cues.
    Cues { cues: Vec<CueInfo> },
    /// List of fixtures.
    Fixtures { fixtures: Vec<FixtureInfo> },
    /// List of surfaces.
    Surfaces { surfaces: Vec<SurfaceInfo> },
    /// List of groups.
    Groups { groups: Vec<GroupInfo> },
    /// Current tempo.
    Tempo { bpm: f32 },
    /// Master level.
    Master { level: f32 },
    /// Blackout state.
    Blackout { enabled: bool },
    /// Video output state.
    VideoOn { enabled: bool },
    /// Scene created/updated/launched.
    SceneAction { success: bool, message: String },
    /// Cue toggled.
    CueAction { success: bool, message: String },
    /// Value set.
    ValueSet { success: bool, message: String },
    /// Undo/redo performed.
    HistoryAction { success: bool, message: String },
    /// History list.
    History { undo: Vec<String>, redo: Vec<String> },
    /// Error response.
    Error { message: String },
    /// State change notification (for subscriptions).
    StateChanged { changes: Vec<String> },
}

/// Information about a scene.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneInfo {
    pub index: usize,
    pub name: String,
    pub fade: f32,
    pub has_timeline: bool,
    pub is_current: bool,
}

/// Information about a cue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CueInfo {
    pub index: usize,
    pub name: String,
    pub is_active: bool,
    pub has_timeline: bool,
}

/// Information about a fixture (canvas element).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixtureInfo {
    pub index: usize,
    pub name: String,
    pub kind: String, // "MovingHead" or "LedBar"
    pub patch_number: Option<u32>,
    pub address: String,
    pub locked: bool,
    pub position: (f32, f32),
    pub attributes: BTreeMap<String, f32>,
}

/// Information about a surface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceInfo {
    pub index: usize,
    pub name: String,
    pub media_index: Option<usize>,
    pub media_name: Option<String>,
    pub opacity: f32,
    pub locked: bool,
}

/// Information about a group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupInfo {
    pub index: usize,
    pub name: String,
    pub kind: Option<String>,
    pub member_count: usize,
    pub locked: bool,
}

/// JSON-RPC 2.0 request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Option<serde_json::Value>,
    pub method: String,
    pub params: Option<serde_json::Value>,
}

/// JSON-RPC 2.0 response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

/// JSON-RPC 2.0 error.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl JsonRpcResponse {
    pub fn success(id: Option<serde_json::Value>, result: serde_json::Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn error(id: Option<serde_json::Value>, code: i32, message: String) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(JsonRpcError { code, message, data: None }),
        }
    }
}
