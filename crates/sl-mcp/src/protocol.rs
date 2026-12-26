//! What the AI bridge (`sl-mcp`, run by Claude Code or Claude Desktop) and
//! softlight say to each other through the local door (`door.rs`): one
//! JSON line per message. The bridge sends an `Envelope` (a number and a
//! `Request`), softlight answers a `Reply` with the same number and an
//! `Outcome`: done, with what to tell the AI, or refused, and why. Every
//! text is French, for the AI to repeat to the user.
//!
//! Fixtures, groups, scenes, cues, surfaces and media are named as the
//! user sees them (a name, or the number shown in a list, from 1), never
//! by an internal index. A field the AI forgot is never given a default:
//! the request does not parse, and is refused (`parse_request`).
//!
//! What the AI may never do is not in this list: lifting the emergency
//! blackout (`Blackout` only puts it on; only a human lifts it), lighting
//! the lasers (`CutLasers` only cuts them), touching the patch, choosing a
//! file (`SaveShow` only writes the show's own). The plan moves only as a
//! hand moves it: in Edit mode, never what is locked (`MoveSurface`,
//! `MoveFixture`, `TurnFixtures`).
//!
//! Used by both ends: `sl-mcp`'s main loop, and softlight's bridge
//! (`apps/softlight/src/ai_bridge`), on their connection threads.

use serde::{Deserialize, Serialize};

/// The longest line either end reads, in bytes: a longer one is refused
/// and the connection closed (nothing legitimate comes near it).
pub const MAX_LINE: usize = 1024 * 1024;

/// One thing the AI asks of softlight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    // ---------------------------------------------------------- reading
    /// The show at a glance: mode, master, blackout, tempo, scene, cues.
    GetShowState,
    /// The fixtures, with their group and what they can do.
    ListFixtures,
    /// The groups and their members.
    ListGroups,
    /// The scenes, the current one marked.
    ListScenes,
    /// The cues, the running ones marked.
    ListCues,
    /// The surfaces, with what each plays.
    ListSurfaces,
    /// The media library (pictures, videos, materials, effects).
    ListMedia,
    /// The looks of the Palettes panel (colours, gobos, beam, positions,
    /// movements, intensities, the user's palettes) these fixtures can take.
    ListLooks { targets: Vec<String> },
    /// What Ctrl+Z and Ctrl+Y would undo and redo.
    GetHistory,
    /// The big timelines, the one in place marked with where it is.
    ListTimelines,

    // ------------------------------------- settings (one step to undo)
    /// A colour, as `#RRGGBB` or the name of a standard colour.
    SetColor { targets: Vec<String>, color: String },
    /// The intensity, 0 to 1.
    SetIntensity { targets: Vec<String>, level: f32 },
    /// One attribute (pan, tilt, zoom, focus, iris, frost…), 0 to 1.
    SetAttribute { targets: Vec<String>, attribute: String, value: f32 },
    /// A look of the Palettes panel, by its family and name (and its line
    /// when two have the same name): a colour, a gobo, a position, a
    /// movement, a user's palette… A movement already running stops.
    PlayLook {
        targets: Vec<String>,
        family: String,
        label: String,
        #[serde(default)]
        row: Option<String>,
    },
    /// Stops the movements of these fixtures, smoothly.
    StopMovements { targets: Vec<String> },
    /// « Tout relâcher »: every fixture back to the current scene.
    ReleaseAll,
    /// What a surface plays (`None`: nothing). The field must be given,
    /// as `null` for nothing.
    SetSurfaceMedia {
        surface: String,
        #[serde(deserialize_with = "given")]
        media: Option<String>,
    },
    /// The effects laid over a surface's media, in order (empty: none).
    SetSurfaceEffects { surface: String, effects: Vec<EffectChoice> },
    /// A surface's opacity, 0 to 1.
    SetSurfaceOpacity { surface: String, level: f32 },
    /// Records what plays as a new scene with this name.
    StoreScene { name: String },
    /// Writes what plays into the current scene.
    UpdateScene,
    /// A new cue holding the settings of these fixtures.
    CreateCue { name: String, targets: Vec<String> },
    /// A surface's blend mode with what is under it: Normal, Addition,
    /// Produit or Écran.
    SetSurfaceBlend { surface: String, mode: String },
    /// The volume of the video a surface plays, 0 to 1, under the general
    /// volume (`SetSoundVolume`).
    SetSurfaceVolume { surface: String, level: f32 },
    /// Moves a surface on the plan: the middle of the rectangle around it
    /// goes to `x`, `y`, in metres from the stage's top left corner (the
    /// audience is at the bottom).
    MoveSurface { surface: String, x: f32, y: f32 },
    /// Moves a fixture on the plan, its middle to `x`, `y`, as
    /// `MoveSurface`.
    MoveFixture { fixture: String, x: f32, y: f32 },
    /// Turns the fixed fixtures (LED bars, tubes) among `targets` to
    /// `angle` degrees, clockwise on the plan; 0 is horizontal.
    TurnFixtures { targets: Vec<String>, angle: f32 },

    // --------------------------------- playing (never a step, as by hand)
    /// Launches a scene.
    LaunchScene { scene: String },
    /// Go: the next scene.
    Go,
    /// Starts a cue, or stops it if it runs.
    ToggleCue { cue: String },
    /// Stops every running cue.
    StopAllCues,
    /// The master, 0 to 1.
    SetMaster { level: f32 },
    /// The tempo, in beats per minute.
    SetTempo { bpm: f32 },
    /// Puts the emergency blackout on. There is no way to lift it from here.
    Blackout,
    /// Shows the video outputs on their screens, or takes them off.
    SetVideo { on: bool },
    /// Starts a big timeline from its beginning, in place of the one there.
    StartTimeline { timeline: String },
    /// Pauses the big timeline in place, or plays it on from where it was.
    PauseTimeline,
    /// Takes the big timeline in place out; the scene goes on.
    StopTimeline,
    /// « Enchaînement auto »: the scenes follow one another on the tempo.
    SetAuto { on: bool },
    /// Cuts every laser (the top bar's switch). There is no way to light
    /// them from here: only a human does, on the screen.
    CutLasers,

    // --------- this computer and the show's file (never a step, as by hand)
    /// « Source du tempo »: manuel, son du PC or entrée son, from the
    /// system's default device.
    SetTempoSource { source: String },
    /// « Son des vidéos » of this computer, on or off.
    SetVideoSound { on: bool },
    /// The general volume of this computer's sound (the videos and the big
    /// timelines' songs), 0 to 1.
    SetSoundVolume { level: f32 },
    /// « Lien OSC » of this computer (MadMapper, other computers): on or
    /// off, where it sends (an address of the local network, with or
    /// without its port), who leads (softlight, l'autre, les deux) and
    /// what is shared (tempo, premier temps, scènes, couleur). Each field
    /// must be given, `null` to keep it as it is.
    SetOscLink {
        #[serde(deserialize_with = "given")]
        on: Option<bool>,
        #[serde(deserialize_with = "given")]
        send_to: Option<String>,
        #[serde(deserialize_with = "given")]
        lead: Option<String>,
        #[serde(deserialize_with = "given")]
        share: Option<Vec<String>>,
    },
    /// Ctrl+S: the show written to its own file. Never a file dialog: a
    /// show never saved is refused.
    SaveShow,

    // ----------------------------------------------------------- history
    /// Ctrl+Z.
    Undo,
    /// Ctrl+Y.
    Redo,
}

/// An optional value that must still be given (`null` for none): serde
/// would otherwise take a forgotten one for « none ».
fn given<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(deserializer)
}

/// One effect of a surface, by the effect's name or number in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectChoice {
    pub effect: String,
    /// How strongly it mixes over the picture below, 0 to 1.
    pub amount: f32,
}

/// softlight's answer to one request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Done; what to tell the AI (a list, or what changed).
    Done(String),
    /// Not done, and why.
    Refused(String),
}

/// A request on the wire, with its number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: u64,
    pub request: Request,
}

/// An answer on the wire, with the number of its request (`0` when the
/// line could not even be read).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub id: u64,
    pub outcome: Outcome,
}

/// A request from a tool's name and its arguments (a JSON object), as the
/// AI sends them. A missing or unknown field, or a value of the wrong
/// kind, is refused in plain words: nothing is ever guessed.
pub fn parse_request(tool: &str, arguments: serde_json::Value) -> Result<Request, String> {
    let mut object = match arguments {
        serde_json::Value::Object(map) => map,
        serde_json::Value::Null => serde_json::Map::new(),
        _ => return Err("les paramètres doivent être un objet JSON".to_owned()),
    };
    if object.contains_key("type") {
        return Err(format!("paramètre inconnu : « type » ({tool}). Rien n'a été fait."));
    }
    object.insert("type".to_owned(), serde_json::Value::String(tool.to_owned()));
    let given: Vec<String> = object.keys().cloned().collect();
    let request: Request = serde_json::from_value(serde_json::Value::Object(object)).map_err(|e| explain(tool, &e.to_string()))?;
    // serde lets extra fields through a tagged enum: each one given must
    // be one the request has (a stray « enabled: false » never passes).
    let known = serde_json::to_value(&request).map_err(|e| e.to_string())?;
    if let Some(stray) = given.iter().find(|k| known.get(k.as_str()).is_none()) {
        return Err(format!("paramètre inconnu : « {stray} » ({tool}). Rien n'a été fait."));
    }
    Ok(request)
}

/// serde's message, in French.
fn explain(tool: &str, error: &str) -> String {
    if let Some(field) = between(error, "missing field `", "`") {
        return format!("paramètre manquant : « {field} » ({tool}). Rien n'a été fait.");
    }
    if let Some(field) = between(error, "unknown field `", "`") {
        return format!("paramètre inconnu : « {field} » ({tool}). Rien n'a été fait.");
    }
    if error.contains("unknown variant") {
        return format!("outil inconnu : « {tool} »");
    }
    format!("paramètres invalides pour {tool} : {error}. Rien n'a été fait.")
}

/// The text between `start` and the next `end` in `text`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let length = text[from..].find(end)?;
    Some(&text[from..from + length])
}

/// A message as one line of JSON, with its end of line.
pub fn to_line<T: Serialize>(message: &T) -> Result<Vec<u8>, serde_json::Error> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    Ok(line)
}

/// Lines out of bytes received in pieces: whole lines come out, the rest
/// waits for the next piece. Used by both ends to read the door.
#[derive(Debug, Default)]
pub struct Lines {
    pending: Vec<u8>,
}

impl Lines {
    /// Adds received bytes; returns the whole lines now complete (without
    /// their end of line). `Err` when a line grows past `MAX_LINE`.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, String> {
        self.pending.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            let text = String::from_utf8_lossy(&line[..end]).trim().to_owned();
            if !text.is_empty() {
                lines.push(text);
            }
        }
        if self.pending.len() > MAX_LINE {
            self.pending.clear();
            return Err("message trop long".to_owned());
        }
        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tool_call_becomes_its_request() {
        let request = parse_request("set_intensity", json!({ "targets": ["Lyres face"], "level": 0.5 })).unwrap();
        assert_eq!(request, Request::SetIntensity { targets: vec!["Lyres face".to_owned()], level: 0.5 });
        assert_eq!(parse_request("go", json!({})).unwrap(), Request::Go);
        assert_eq!(parse_request("go", serde_json::Value::Null).unwrap(), Request::Go);
        let look = parse_request("play_look", json!({ "targets": ["A"], "family": "Couleur", "label": "Rouge" })).unwrap();
        assert!(matches!(look, Request::PlayLook { row: None, .. }), "the line is optional");
    }

    #[test]
    fn a_forgotten_parameter_is_refused_never_guessed() {
        let refused = parse_request("launch_scene", json!({})).unwrap_err();
        assert!(refused.contains("paramètre manquant : « scene »"), "{refused}");
        let refused = parse_request("set_master", json!({ "niveau": 0.3 })).unwrap_err();
        assert!(refused.contains("paramètre"), "{refused}");
        let refused = parse_request("set_video", json!({})).unwrap_err();
        assert!(refused.contains("« on »"), "{refused}");
        let refused = parse_request("set_surface_media", json!({ "surface": "Écran" })).unwrap_err();
        assert!(refused.contains("« media »"), "nothing is taken off a surface by omission: {refused}");
    }

    #[test]
    fn the_blackout_cannot_be_lifted_through_the_protocol() {
        // `blackout` has no parameter: whatever the AI adds, it never
        // turns into « off ».
        assert_eq!(parse_request("blackout", json!({})).unwrap(), Request::Blackout);
        assert!(parse_request("blackout", json!({ "enabled": false })).is_err());
        assert!(parse_request("set_blackout", json!({ "enabled": false })).is_err());
    }

    #[test]
    fn the_plan_the_timelines_and_the_file_take_what_they_say() {
        let moved = parse_request("move_surface", json!({ "surface": "Écran", "x": 4.0, "y": 2.5 })).unwrap();
        assert_eq!(moved, Request::MoveSurface { surface: "Écran".to_owned(), x: 4.0, y: 2.5 });
        let refused = parse_request("move_surface", json!({ "surface": "Écran", "x": 4.0 })).unwrap_err();
        assert!(refused.contains("« y »"), "a place is never half guessed: {refused}");
        let refused = parse_request("turn_fixtures", json!({ "targets": ["Tubes"] })).unwrap_err();
        assert!(refused.contains("« angle »"), "{refused}");
        assert_eq!(parse_request("start_timeline", json!({ "timeline": "1" })).unwrap(), Request::StartTimeline { timeline: "1".to_owned() });
        assert!(parse_request("set_video_sound", json!({})).unwrap_err().contains("« on »"));
        assert!(parse_request("set_auto", json!({})).unwrap_err().contains("« on »"));
        assert_eq!(parse_request("save_show", json!({})).unwrap(), Request::SaveShow);
        assert!(parse_request("save_show", json!({ "path": "/tmp/x.softlight" })).is_err(), "never a file of the AI's choosing");
    }

    #[test]
    fn the_lasers_can_only_be_cut_through_the_protocol() {
        // `cut_lasers` has no parameter: nothing turns it into « on ».
        assert_eq!(parse_request("cut_lasers", json!({})).unwrap(), Request::CutLasers);
        assert!(parse_request("cut_lasers", json!({ "on": true })).is_err());
        for tool in ["light_lasers", "set_lasers", "set_laser", "laser_on"] {
            assert!(parse_request(tool, json!({ "on": true })).is_err(), "{tool}");
        }
    }

    #[test]
    fn a_stray_parameter_is_refused() {
        let refused = parse_request("set_tempo", json!({ "bpm": 120, "fade": 2 })).unwrap_err();
        assert!(refused.contains("« fade »"), "{refused}");
        assert!(parse_request("go", json!({ "type": "blackout" })).is_err());
    }

    #[test]
    fn a_wrong_kind_of_value_is_refused() {
        assert!(parse_request("set_intensity", json!({ "targets": ["A"], "level": "fort" })).is_err());
        assert!(parse_request("set_tempo", json!([120])).is_err());
    }

    #[test]
    fn an_unknown_tool_is_refused() {
        let refused = parse_request("set_patch", json!({})).unwrap_err();
        assert!(refused.contains("outil inconnu"), "{refused}");
    }

    #[test]
    fn messages_go_both_ways_on_one_line() {
        let envelope = Envelope { id: 7, request: Request::SetSurfaceMedia { surface: "Écran".to_owned(), media: None } };
        let line = to_line(&envelope).unwrap();
        assert_eq!(line.iter().filter(|b| **b == b'\n').count(), 1);
        assert_eq!(serde_json::from_slice::<Envelope>(&line).unwrap(), envelope);
        let reply = Reply { id: 7, outcome: Outcome::Refused("non".to_owned()) };
        assert_eq!(serde_json::from_slice::<Reply>(&to_line(&reply).unwrap()).unwrap(), reply);
    }

    #[test]
    fn lines_come_out_whole_whatever_the_pieces() {
        let mut lines = Lines::default();
        assert!(lines.push(b"{\"a\"").unwrap().is_empty());
        assert_eq!(lines.push(b":1}\n\n{\"b\":2}\n{\"c\"").unwrap(), vec!["{\"a\":1}", "{\"b\":2}"]);
        assert_eq!(lines.push(b":3}\n").unwrap(), vec!["{\"c\":3}"]);
    }

    #[test]
    fn a_line_without_end_is_cut_off() {
        let mut lines = Lines::default();
        assert!(lines.push(&vec![b'x'; MAX_LINE + 1]).is_err());
        assert_eq!(lines.push(b"{}\n").unwrap(), vec!["{}"], "the next line reads again");
    }
}
