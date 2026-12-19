//! MCP (Model Context Protocol) listener for softlight.
//!
//! This module runs inside the softlight application and listens for
//! connections from the MCP server on a Unix domain socket (or named pipe on Windows).
//! It handles JSON-RPC requests and executes commands on the show/patch.
//!
//! The listener runs in a separate thread with blocking I/O to avoid requiring
//! a tokio runtime on the main thread.

use anyhow::{Context, Result};
use serde_json::{json};
use sl_mcp::protocol::{
    JsonRpcRequest, JsonRpcResponse, Request, Response, socket_path,
    SceneInfo, CueInfo, FixtureInfo, SurfaceInfo, GroupInfo,
};
use std::collections::BTreeMap;
use std::os::unix::net::{UnixListener, UnixStream};

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tracing::{debug, error, info};

use crate::model::{Show, Kind};
use crate::state::{Setting, Value};
use sl_show::command::Command;
use sl_show::patch::FixtureId;

/// State for the MCP listener.
#[derive(Debug)]
pub struct McpListenerState {
    /// Whether the listener is enabled.
    pub enabled: bool,
    /// Thread handle for the listener (None if not running).
    thread_handle: Option<thread::JoinHandle<()>>,
    /// Shutdown signal.
    shutdown: Arc<Mutex<bool>>,
}

impl McpListenerState {
    pub fn new() -> Self {
        Self {
            enabled: false,
            thread_handle: None,
            shutdown: Arc::new(Mutex::new(false)),
        }
    }
}

impl Default for McpListenerState {
    fn default() -> Self {
        Self::new()
    }
}

/// Start the MCP listener in a background thread.
pub fn start_mcp_listener(
    app: Arc<Mutex<crate::DesignApp>>,
    state: &mut McpListenerState,
) -> Result<()> {
    if state.enabled {
        return Ok(());
    }

    let path = socket_path();
    
    // Remove old socket file if it exists
    if path.exists() {
        std::fs::remove_file(&path).ok();
    }

    let listener = UnixListener::bind(&path)
        .with_context(|| format!("Failed to bind MCP socket at {:?}", path))?;
    
    info!("MCP listener started on {:?}", path);

    *state.shutdown.lock().unwrap_or_else(|e| e.into_inner()) = false;
    let shutdown = state.shutdown.clone();
    let app_clone = app.clone();

    let handle = thread::spawn(move || {
        listener.set_nonblocking(false).ok();
        
        loop {
            if *shutdown.lock().unwrap_or_else(|e| e.into_inner()) {
                break;
            }
            
            match listener.accept() {
                Ok((stream, _)) => {
                    let app = app_clone.clone();
                    let shutdown = shutdown.clone();
                    thread::spawn(move || {
                        if let Err(e) = handle_connection(stream, app, shutdown) {
                            error!("MCP connection error: {}", e);
                        }
                    });
                }
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::WouldBlock {
                        thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                    if *shutdown.lock().unwrap_or_else(|e| e.into_inner()) {
                        break;
                    }
                    error!("MCP listener accept error: {}", e);
                    thread::sleep(Duration::from_millis(1000));
                }
            }
        }
        info!("MCP listener thread stopped");
    });

    state.thread_handle = Some(handle);
    state.enabled = true;
    Ok(())
}

/// Stop the MCP listener.
pub fn stop_mcp_listener(state: &mut McpListenerState) {
    if !state.enabled {
        return;
    }
    
    *state.shutdown.lock().unwrap_or_else(|e| e.into_inner()) = true;
    
    let path = socket_path();
    let _ = UnixStream::connect(&path);
    
    if let Some(handle) = state.thread_handle.take() {
        let _ = handle.join();
    }
    
    if path.exists() {
        std::fs::remove_file(&path).ok();
    }
    
    state.enabled = false;
    info!("MCP listener stopped");
}

/// Handle a single connection from the MCP server.
fn handle_connection(
    stream: UnixStream,
    app: Arc<Mutex<crate::DesignApp>>,
    shutdown: Arc<Mutex<bool>>,
) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};
    
    // Split stream into read and write halves
    let mut reader = BufReader::new(stream.try_clone().context("Failed to clone socket")?);
    let mut writer = stream;
    let mut line = String::new();

    loop {
        if *shutdown.lock().unwrap_or_else(|e| e.into_inner()) {
            break;
        }
        
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                debug!("MCP received: {}", line);
                
                let response = handle_request(line, &app);
                
                let response_bytes = match serde_json::to_vec(&response) {
                    Ok(b) => b,
                    Err(e) => {
                        error!("Failed to serialize response: {}", e);
                        let err_resp = JsonRpcResponse::error(None, -32603, "Internal error".to_string());
                        serde_json::to_vec(&err_resp).unwrap_or_else(|_| Vec::new())
                    }
                };
                
                if let Err(e) = writer.write_all(&response_bytes) {
                    error!("Failed to write response: {}", e);
                    break;
                }
                if let Err(e) = writer.write_all(b"\n") {
                    error!("Failed to write newline: {}", e);
                    break;
                }
                if let Err(e) = writer.flush() {
                    error!("Failed to flush: {}", e);
                    break;
                }
            }
            Err(e) => {
                if *shutdown.lock().unwrap_or_else(|e| e.into_inner()) {
                    break;
                }
                error!("MCP read error: {}", e);
                break;
            }
        }
    }
    debug!("MCP connection closed");
    Ok(())
}

/// Handle a JSON-RPC request.
fn handle_request(
    line: &str,
    app: &Arc<Mutex<crate::DesignApp>>,
) -> JsonRpcResponse {
    let request: JsonRpcRequest = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(e) => {
            return JsonRpcResponse::error(None, -32700, format!("Parse error: {}", e));
        }
    };

    let id = request.id.clone();
    
    if request.jsonrpc != "2.0" {
        return JsonRpcResponse::error(id, -32600, "Invalid JSON-RPC version".to_string());
    }

    let method = request.method.as_str();
    let params = request.params.unwrap_or(json!({}));

    let result = match method {
        "request" => {
            let req: Request = match serde_json::from_value(params) {
                Ok(r) => r,
                Err(e) => return JsonRpcResponse::error(id, -32602, format!("Invalid params: {}", e)),
            };
            let mut app_guard = match app.lock() {
                Ok(g) => g,
                Err(e) => return JsonRpcResponse::error(id, -32603, format!("Lock error: {}", e)),
            };
            execute_request(req, &mut app_guard)
        }
        _ => Err(anyhow::anyhow!("Method not found: {}", method)),
    };

    match result {
        Ok(response) => {
            let value = match serde_json::to_value(response) {
                Ok(v) => v,
                Err(e) => return JsonRpcResponse::error(id, -32603, format!("Serialization error: {}", e)),
            };
            JsonRpcResponse::success(id, value)
        }
        Err(e) => JsonRpcResponse::error(id, -32603, e.to_string()),
    }
}

/// Execute a request and return a response.
fn execute_request(
    request: Request,
    app: &mut crate::DesignApp,
) -> Result<Response> {
    let show = &mut app.show;
    let patch = &mut app.patch;
    
    match request {
        Request::GetShowState => {
            Ok(Response::ShowState { text: format_show_state(show) })
        }
        Request::GetScenes => {
            Ok(Response::Scenes { scenes: get_scenes(show) })
        }
        Request::GetCues => {
            Ok(Response::Cues { cues: get_cues(show) })
        }
        Request::GetFixtures => {
            Ok(Response::Fixtures { fixtures: get_fixtures(show) })
        }
        Request::GetSurfaces => {
            Ok(Response::Surfaces { surfaces: get_surfaces(show) })
        }
        Request::GetGroups => {
            Ok(Response::Groups { groups: get_groups(show) })
        }
        Request::GetTempo => {
            Ok(Response::Tempo { bpm: show.bpm })
        }
        Request::GetMaster => {
            Ok(Response::Master { level: show.master })
        }
        Request::GetBlackout => {
            Ok(Response::Blackout { enabled: show.blackout })
        }
        Request::GetVideoOn => {
            Ok(Response::VideoOn { enabled: show.video_on })
        }
        Request::CreateScene { name, fade } => {
            create_scene(show, name, fade)
        }
        Request::UpdateScene { index } => {
            update_scene(show, index)
        }
        Request::LaunchScene { index, fade } => {
            launch_scene(show, index, fade)
        }
        Request::GoNextScene => {
            go_next_scene(show)
        }
        Request::StopScene { fade } => {
            stop_scene(show, fade)
        }
        Request::ToggleCue { index } => {
            toggle_cue(show, index)
        }
        Request::SetMaster { level } => {
            set_master(show, level)
        }
        Request::SetBlackout { enabled } => {
            set_blackout(show, enabled)
        }
        Request::SetVideoOn { enabled } => {
            set_video_on(show, enabled)
        }
        Request::SetTempo { bpm } => {
            set_tempo(show, bpm)
        }
        Request::TapTempo => {
            tap_tempo(show)
        }
        Request::SetFixtureValue { fixture_index, attribute, value } => {
            set_fixture_value(show, patch, fixture_index, attribute, value)
        }
        Request::SetSurfaceMedia { surface_index, media_index } => {
            set_surface_media(show, surface_index, media_index)
        }
        Request::Undo => {
            app.undo_or_redo(&egui::Context::default(), crate::history::Way::Undo);
            Ok(Response::HistoryAction { 
                success: true, 
                message: "Undo triggered".to_string() 
            })
        }
        Request::Redo => {
            app.undo_or_redo(&egui::Context::default(), crate::history::Way::Redo);
            Ok(Response::HistoryAction { 
                success: true, 
                message: "Redo triggered".to_string() 
            })
        }
        Request::GetHistory => {
            let undo = app.history.next_undo().map(|s| s.to_string()).into_iter().collect();
            let redo = app.history.next_redo().map(|s| s.to_string()).into_iter().collect();
            Ok(Response::History { undo, redo })
        }
        Request::Subscribe => {
            Ok(Response::ValueSet { success: true, message: "Subscribed".to_string() })
        }
        Request::Unsubscribe => {
            Ok(Response::ValueSet { success: true, message: "Unsubscribed".to_string() })
        }
    }
}

// --- Helper functions to format show state ---

fn format_show_state(show: &Show) -> String {
    let mut out = String::new();
    out.push_str(&format!("=== softlight Show State ===\n"));
    out.push_str(&format!("Mode: {:?}\n", show.mode));
    out.push_str(&format!("View: {:?}\n", show.view));
    out.push_str(&format!("Tab: {:?}\n", show.tab));
    out.push_str(&format!("BPM: {:.1}\n", show.bpm));
    out.push_str(&format!("Master: {:.2}\n", show.master));
    out.push_str(&format!("Blackout: {}\n", show.blackout));
    out.push_str(&format!("Video On: {}\n", show.video_on));
    out.push_str(&format!("Current Scene: {:?}\n", show.current_scene.map(|i| format!("{} ({})", i, show.scenes.get(i).map(|s| s.name.as_str()).unwrap_or("?")))));
    out.push_str(&format!("Active Cues: {}\n", show.active_cues.iter().map(|(i, _)| format!("{} ({})", i, show.cues.get(*i).map(|c| c.name.as_str()).unwrap_or("?"))).collect::<Vec<_>>().join(", ")));
    out.push_str(&format!("Fixtures: {}\n", show.elements.len()));
    out.push_str(&format!("Surfaces: {}\n", show.surfaces.len()));
    out.push_str(&format!("Groups: {}\n", show.groups.len()));
    out.push_str(&format!("Scenes: {}\n", show.scenes.len()));
    out.push_str(&format!("Cues: {}\n", show.cues.len()));
    out.push_str(&format!("Outputs: {}\n", show.outputs.len()));
    out.push_str(&format!("Library entries: {}\n", show.library.len()));
    out.push_str(&format!("Selection: {:?}\n", show.selection));
    out.push_str(&format!("Focus: {:?}\n", show.focus));
    out.push_str(&format!("Stage: {:.1}m x {:.1}m\n", show.stage.width(), show.stage.depth()));
    out.push_str(&format!("Notes: {}\n", if show.notes.is_empty() { "(empty)" } else { &show.notes }));
    out
}

fn get_scenes(show: &Show) -> Vec<SceneInfo> {
    show.scenes.iter().enumerate().map(|(i, s)| SceneInfo {
        index: i,
        name: s.name.clone(),
        fade: s.fade,
        has_timeline: !s.timeline.lanes.is_empty(),
        is_current: Some(i) == show.current_scene,
    }).collect()
}

fn get_cues(show: &Show) -> Vec<CueInfo> {
    show.cues.iter().enumerate().map(|(i, c)| CueInfo {
        index: i,
        name: c.name.clone(),
        is_active: show.active_cues.iter().any(|(idx, _)| *idx == i),
        has_timeline: !c.timeline.lanes.is_empty(),
    }).collect()
}

fn get_fixtures(show: &Show) -> Vec<FixtureInfo> {
    show.elements.iter().enumerate().map(|(i, e)| {
        FixtureInfo {
            index: i,
            name: e.name.clone(),
            kind: match e.kind { Kind::MovingHead => "MovingHead", Kind::LedBar => "LedBar" }.to_string(),
            patch_number: e.fixture,
            address: e.address.clone(),
            locked: e.locked,
            position: (e.pos.x, e.pos.y),
            attributes: BTreeMap::new(),
        }
    }).collect()
}

fn get_surfaces(show: &Show) -> Vec<SurfaceInfo> {
    show.surfaces.iter().enumerate().map(|(i, s)| {
        // Get media and opacity from the live state
        let media_idx = show.live.media(Setting::SurfaceMedia(i));
        let media_name = media_idx.and_then(|idx| show.library.get(idx)).map(|m| m.name.clone());
        let opacity = show.live.number(Setting::SurfaceOpacity(i), 1.0);
        SurfaceInfo {
            index: i,
            name: s.name.clone(),
            media_index: media_idx,
            media_name,
            opacity,
            locked: s.locked,
        }
    }).collect()
}

fn get_groups(show: &Show) -> Vec<GroupInfo> {
    show.groups.iter().enumerate().map(|(i, g)| GroupInfo {
        index: i,
        name: g.name.clone(),
        kind: g.kind.map(|k| match k { Kind::MovingHead => "MovingHead", Kind::LedBar => "LedBar" }.to_string()),
        member_count: g.members.len(),
        locked: g.locked,
    }).collect()
}

// --- Command implementations ---

fn create_scene(show: &mut Show, name: String, fade: Option<f32>) -> Result<Response> {
    use crate::model::Scene;
    use crate::timeline::Timeline;
    
    let fade_time = fade.unwrap_or(crate::model::DEFAULT_FADE);
    let scene = Scene {
        name,
        state: show.live.clone(),
        timeline: Timeline::default(),
        fade: fade_time,
    };
    show.scenes.push(scene);
    let index = show.scenes.len() - 1;
    Ok(Response::SceneAction { 
        success: true, 
        message: format!("Scene '{}' created at index {} with fade {:.1}s", show.scenes[index].name, index, fade_time) 
    })
}

fn update_scene(show: &mut Show, index: usize) -> Result<Response> {
    if let Some(scene) = show.scenes.get_mut(index) {
        scene.state = show.live.clone();
        Ok(Response::SceneAction { 
            success: true, 
            message: format!("Scene '{}' updated with current live state", scene.name) 
        })
    } else {
        Ok(Response::SceneAction { 
            success: false, 
            message: format!("Scene index {} out of range", index) 
        })
    }
}

fn launch_scene(show: &mut Show, index: usize, _fade: Option<f32>) -> Result<Response> {
    if index >= show.scenes.len() {
        return Ok(Response::SceneAction { 
            success: false, 
            message: format!("Scene index {} out of range", index) 
        });
    }
    
    show.launch_scene(index);
    Ok(Response::SceneAction { 
        success: true, 
        message: format!("Scene '{}' launched", show.scenes[index].name) 
    })
}

fn go_next_scene(show: &mut Show) -> Result<Response> {
    show.go();
    Ok(Response::SceneAction { 
        success: true, 
        message: "Next scene triggered".to_string() 
    })
}

fn stop_scene(show: &mut Show, _fade: Option<f32>) -> Result<Response> {
    show.current_scene = None;
    show.active_cues.clear();
    Ok(Response::SceneAction { 
        success: true, 
        message: "Scene stopped".to_string() 
    })
}

fn toggle_cue(show: &mut Show, index: usize) -> Result<Response> {
    if index >= show.cues.len() {
        return Ok(Response::CueAction { 
            success: false, 
            message: format!("Cue index {} out of range", index) 
        });
    }
    
    let _was_active = show.active_cues.iter().any(|(i, _)| *i == index);
    show.toggle_cue(index);
    let is_active = show.active_cues.iter().any(|(i, _)| *i == index);
    Ok(Response::CueAction { 
        success: true, 
        message: format!("Cue '{}' {}", show.cues[index].name, if is_active { "started" } else { "stopped" }) 
    })
}

fn set_master(show: &mut Show, level: f32) -> Result<Response> {
    let level = level.clamp(0.0, 1.0);
    show.master = level;
    Ok(Response::ValueSet { 
        success: true, 
        message: format!("Master set to {:.0}%", level * 100.0) 
    })
}

fn set_blackout(show: &mut Show, enabled: bool) -> Result<Response> {
    show.blackout = enabled;
    Ok(Response::ValueSet { 
        success: true, 
        message: if enabled { "Emergency blackout ACTIVATED" } else { "Blackout released" }.to_string() 
    })
}

fn set_video_on(show: &mut Show, enabled: bool) -> Result<Response> {
    show.video_on = enabled;
    Ok(Response::ValueSet { 
        success: true, 
        message: format!("Video output {}", if enabled { "enabled" } else { "disabled" }) 
    })
}

fn set_tempo(show: &mut Show, bpm: f32) -> Result<Response> {
    let bpm = bpm.clamp(20.0, 300.0);
    show.set_bpm(bpm);
    Ok(Response::ValueSet { 
        success: true, 
        message: format!("Tempo set to {:.1} BPM", bpm) 
    })
}

fn tap_tempo(show: &mut Show) -> Result<Response> {
    show.tap(show.now);
    Ok(Response::ValueSet { 
        success: true, 
        message: format!("Tap tempo: {:.1} BPM", show.bpm) 
    })
}

fn set_fixture_value(
    show: &mut Show,
    patch: &mut sl_show::Show,
    fixture_index: usize,
    attribute: String,
    value: Option<f32>,
) -> Result<Response> {
    if fixture_index >= show.elements.len() {
        return Ok(Response::ValueSet { 
            success: false, 
            message: format!("Fixture index {} out of range", fixture_index) 
        });
    }
    
    let element = &show.elements[fixture_index];
    let Some(patch_fixture_num) = element.fixture else {
        return Ok(Response::ValueSet { 
            success: false, 
            message: format!("Fixture '{}' is not patched", element.name) 
        });
    };
    
    let attr = parse_attribute(&attribute)?;
    
    let cmd = Command::SetValue {
        fixture: FixtureId(patch_fixture_num),
        attribute: attr,
        value: value.map(|v| v.clamp(0.0, 1.0)),
    };
    
    patch.apply(cmd).map_err(|e| anyhow::anyhow!("{}", e))?;
    
    Ok(Response::ValueSet { 
        success: true, 
        message: format!("Fixture '{}' {} = {}", element.name, attribute, value.map_or("rest".to_string(), |v| format!("{:.2}", v))) 
    })
}

fn parse_attribute(s: &str) -> Result<sl_show::Attribute> {
    use sl_show::fixture_type::Attribute;
    match s.to_lowercase().as_str() {
        "dimmer" | "intensity" => Ok(Attribute::Dimmer),
        "shutter" => Ok(Attribute::Shutter),
        "pan" => Ok(Attribute::Pan),
        "tilt" => Ok(Attribute::Tilt),
        "pan_tilt_speed" | "ptspeed" => Ok(Attribute::PanTiltSpeed),
        "red" => Ok(Attribute::Red),
        "green" => Ok(Attribute::Green),
        "blue" => Ok(Attribute::Blue),
        "white" => Ok(Attribute::White),
        "amber" => Ok(Attribute::Amber),
        "cto" | "ctc" | "ctb" => Ok(Attribute::Cto),
        "color_wheel" | "colorwheel" => Ok(Attribute::ColorWheel),
        "gobo1" | "gobo" => Ok(Attribute::Gobo1),
        "gobo1_rot" | "gobo_rot" => Ok(Attribute::Gobo1Rotation),
        "gobo2" => Ok(Attribute::Gobo2),
        "prism" => Ok(Attribute::Prism),
        "prism_rot" | "prism_rotation" => Ok(Attribute::PrismRotation),
        "iris" => Ok(Attribute::Iris),
        "frost" => Ok(Attribute::Frost),
        "zoom" => Ok(Attribute::Zoom),
        "focus" => Ok(Attribute::Focus),
        "control" => Ok(Attribute::Control),
        _ => Ok(Attribute::Other(s.to_string())),
    }
}

fn set_surface_media(show: &mut Show, surface_index: usize, media_index: Option<usize>) -> Result<Response> {
    if surface_index >= show.surfaces.len() {
        return Ok(Response::ValueSet { 
            success: false, 
            message: format!("Surface index {} out of range", surface_index) 
        });
    }
    
    if let Some(idx) = media_index {
        if idx >= show.library.len() {
            return Ok(Response::ValueSet { 
                success: false, 
                message: format!("Media index {} out of range", idx) 
            });
        }
    }
    
    // Set in live state (this is what scenes/cues store)
    let setting = Setting::SurfaceMedia(surface_index);
    let value = media_index.map_or(Value::Media(None), |idx| Value::Media(Some(idx)));
    show.live.set(setting, value);
    
    let media_name = media_index.and_then(|i| show.library.get(i)).map(|m| m.name.as_str()).unwrap_or("none");
    Ok(Response::ValueSet { 
        success: true, 
        message: format!("Surface {} media set to '{}'", surface_index, media_name) 
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Show;
    use crate::state::{Setting, Value};
    use std::path::Path;
    use sl_mcp::protocol::Response;

    #[test]
    fn format_show_state_includes_key_fields() {
        let show = Show::empty(Path::new("/tmp"));
        let text = format_show_state(&show);
        assert!(text.contains("Mode:"));
        assert!(text.contains("BPM:"));
        assert!(text.contains("Master:"));
        assert!(text.contains("Blackout:"));
        assert!(text.contains("Video On:"));
        assert!(text.contains("Fixtures:"));
        assert!(text.contains("Surfaces:"));
    }

    #[test]
    fn get_scenes_empty_show() {
        let show = Show::empty(Path::new("/tmp"));
        let scenes = get_scenes(&show);
        assert!(scenes.is_empty());
    }

    #[test]
    fn get_cues_empty_show() {
        let show = Show::empty(Path::new("/tmp"));
        let cues = get_cues(&show);
        assert!(cues.is_empty());
    }

    #[test]
    fn get_fixtures_empty_show() {
        let show = Show::empty(Path::new("/tmp"));
        let fixtures = get_fixtures(&show);
        assert!(fixtures.is_empty());
    }

    #[test]
    fn get_surfaces_empty_show() {
        let show = Show::empty(Path::new("/tmp"));
        let surfaces = get_surfaces(&show);
        assert!(surfaces.is_empty());
    }

    #[test]
    fn get_groups_empty_show() {
        let show = Show::empty(Path::new("/tmp"));
        let groups = get_groups(&show);
        assert!(groups.is_empty());
    }

    #[test]
    fn parse_attribute_known() {
        assert!(matches!(parse_attribute("dimmer"), Ok(sl_show::Attribute::Dimmer)));
        assert!(matches!(parse_attribute("pan"), Ok(sl_show::Attribute::Pan)));
        assert!(matches!(parse_attribute("tilt"), Ok(sl_show::Attribute::Tilt)));
        assert!(matches!(parse_attribute("red"), Ok(sl_show::Attribute::Red)));
        assert!(matches!(parse_attribute("gobo1"), Ok(sl_show::Attribute::Gobo1)));
    }

    #[test]
    fn parse_attribute_unknown_becomes_other() {
        let attr = parse_attribute("custom_attr").unwrap();
        assert!(matches!(attr, sl_show::Attribute::Other(s) if s == "custom_attr"));
    }

    #[test]
    fn create_scene_adds_to_list() {
        let mut show = Show::empty(Path::new("/tmp"));
        let resp = create_scene(&mut show, "Test Scene".to_string(), Some(2.0)).unwrap();
        match resp {
            Response::SceneAction { success, message: _ } => assert!(success),
            _ => panic!("Expected SceneAction"),
        }
        assert_eq!(show.scenes.len(), 1);
        assert_eq!(show.scenes[0].name, "Test Scene");
        assert_eq!(show.scenes[0].fade, 2.0);
    }

    #[test]
    fn update_scene_replaces_live_state() {
        let mut show = Show::empty(Path::new("/tmp"));
        show.live.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        let resp = create_scene(&mut show, "Scene 1".to_string(), None).unwrap();
        match resp {
            Response::SceneAction { success, message: _ } => assert!(success),
            _ => panic!("Expected SceneAction"),
        }
        
        show.live.set(Setting::FixtureIntensity(0), Value::Number(0.8));
        
        let resp = update_scene(&mut show, 0).unwrap();
        match resp {
            Response::SceneAction { success, message: _ } => assert!(success),
            _ => panic!("Expected SceneAction"),
        }
        assert_eq!(show.scenes[0].state.get(Setting::FixtureIntensity(0)), Some(&Value::Number(0.8)));
    }

    #[test]
    fn launch_scene_sets_current() {
        let mut show = Show::empty(Path::new("/tmp"));
        let resp = create_scene(&mut show, "Scene 1".to_string(), None).unwrap();
        match resp {
            Response::SceneAction { success, message: _ } => assert!(success),
            _ => panic!("Expected SceneAction"),
        }
        
        let resp = launch_scene(&mut show, 0, None).unwrap();
        match resp {
            Response::SceneAction { success, message: _ } => assert!(success),
            _ => panic!("Expected SceneAction"),
        }
        assert_eq!(show.current_scene, Some(0));
    }

    #[test]
    fn toggle_cue_activates() {
        let mut show = Show::empty(Path::new("/tmp"));
        use crate::model::Cue;
        use crate::timeline::Timeline;
        show.cues.push(Cue { name: "Test Cue".to_string(), state: crate::state::State::default(), timeline: Timeline::default() });
        
        let resp = toggle_cue(&mut show, 0).unwrap();
        match resp {
            Response::CueAction { success, message: _ } => assert!(success),
            _ => panic!("Expected CueAction"),
        }
        assert!(show.active_cues.iter().any(|(i, _)| *i == 0));
    }

    #[test]
    fn set_master_clamps() {
        let mut show = Show::empty(Path::new("/tmp"));
        let resp = set_master(&mut show, 1.5).unwrap();
        match resp {
            Response::ValueSet { success, message: _ } => assert!(success),
            _ => panic!("Expected ValueSet"),
        }
        assert_eq!(show.master, 1.0);
        
        let resp = set_master(&mut show, -0.5).unwrap();
        match resp {
            Response::ValueSet { success, message: _ } => assert!(success),
            _ => panic!("Expected ValueSet"),
        }
        assert_eq!(show.master, 0.0);
    }

    #[test]
    fn set_blackout_toggles() {
        let mut show = Show::empty(Path::new("/tmp"));
        let resp = set_blackout(&mut show, true).unwrap();
        match resp {
            Response::ValueSet { success, message: _ } => assert!(success),
            _ => panic!("Expected ValueSet"),
        }
        assert!(show.blackout);
        
        let resp = set_blackout(&mut show, false).unwrap();
        match resp {
            Response::ValueSet { success, message: _ } => assert!(success),
            _ => panic!("Expected ValueSet"),
        }
        assert!(!show.blackout);
    }

    #[test]
    fn set_tempo_clamps() {
        let mut show = Show::empty(Path::new("/tmp"));
        let resp = set_tempo(&mut show, 500.0).unwrap();
        match resp {
            Response::ValueSet { success, message: _ } => assert!(success),
            _ => panic!("Expected ValueSet"),
        }
        assert_eq!(show.bpm, 300.0);
        
        let resp = set_tempo(&mut show, 10.0).unwrap();
        match resp {
            Response::ValueSet { success, message: _ } => assert!(success),
            _ => panic!("Expected ValueSet"),
        }
        assert_eq!(show.bpm, 20.0);
    }
}
