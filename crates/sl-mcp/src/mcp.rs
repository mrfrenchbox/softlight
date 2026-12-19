//! The Model Context Protocol, as far as `sl-mcp` needs it: JSON-RPC 2.0
//! messages, one per line on the standard input and output. Answered:
//! `initialize`, `ping`, `tools/list` and `tools/call`. A notification
//! (no `id`, such as `notifications/initialized`) is never answered, as
//! the protocol requires. A tool softlight refuses, or a parameter the AI
//! forgot, comes back as the tool's result marked `isError`, with the
//! reason in French, so the AI can correct itself.
//!
//! Called by `main.rs` for each line, on `sl-mcp`'s only thread.

use serde_json::{Value, json};
use sl_mcp::protocol::{Outcome, Request, parse_request};

/// The protocol versions this server speaks; the first is offered when the
/// client asks for another one.
const VERSIONS: [&str; 4] = ["2025-06-18", "2025-11-25", "2025-03-26", "2024-11-05"];

/// What the AI reads once, when it starts the server.
const INSTRUCTIONS: &str = "Pilote softlight, la régie lumière et vidéo ouverte sur ce PC, pendant la préparation ou le spectacle. \
Lis d'abord l'état (get_show_state, list_groups, list_fixtures, list_looks). Les projecteurs, groupes, scènes, cues, surfaces et médias se désignent par leur nom ou leur numéro dans les listes. \
Les réglages (couleurs, intensité, positions, effets, palettes, médias, scènes et cues enregistrées) deviennent chacun une étape que Ctrl+Z annule ; lancer une scène, une cue, Go, le master et le tempo jouent et ne s'annulent pas. \
Le noir d'urgence (blackout) coupe toute la lumière ; seul un humain le lève. Le patch et le plan ne sont pas accessibles. \
Chaque action s'affiche dans la barre d'état de softlight. Si softlight ne répond pas, l'utilisateur doit cocher « Autoriser l'IA » dans le menu ☰.";

/// Something that answers requests: softlight through the door
/// (`link::Link`), or a stand-in in tests.
pub trait Ask {
    fn ask(&mut self, request: &Request) -> Outcome;
}

impl Ask for crate::link::Link {
    fn ask(&mut self, request: &Request) -> Outcome {
        Self::ask(self, request)
    }
}

/// The answer to one line from the AI, if it needs one.
pub fn answer(line: &str, softlight: &mut impl Ask) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(e) => return Some(error(&Value::Null, -32700, &format!("JSON illisible : {e}"))),
    };
    let Some(object) = message.as_object() else {
        return Some(error(&Value::Null, -32600, "un message à la fois, sous forme d'objet JSON"));
    };
    // An answer from the client to a request of ours (none is ever sent),
    // or a notification: nothing to say.
    let method = object.get("method")?.as_str()?;
    let id = object.get("id")?.clone();
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => initialize(&params),
        "ping" => json!({}),
        "tools/list" => crate::tools::definitions(),
        "tools/call" => call(&params, softlight),
        _ => return Some(error(&id, -32601, &format!("méthode inconnue : {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked.filter(|v| VERSIONS.contains(v)).unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "softlight", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn call(params: &Value, softlight: &mut impl Ask) -> Value {
    let Some(tool) = params.get("name").and_then(Value::as_str) else {
        return tool_result("nom d'outil manquant", true);
    };
    let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
    match parse_request(tool, arguments) {
        Err(why) => tool_result(&why, true),
        Ok(request) => match softlight.ask(&request) {
            Outcome::Done(text) => tool_result(&text, false),
            Outcome::Refused(why) => tool_result(&why, true),
        },
    }
}

fn tool_result(text: &str, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A softlight that does everything and remembers what it was asked.
    #[derive(Default)]
    struct Stand {
        asked: Vec<Request>,
    }

    impl Ask for Stand {
        fn ask(&mut self, request: &Request) -> Outcome {
            self.asked.push(request.clone());
            match request {
                Request::LaunchScene { scene } if scene == "Inconnue" => Outcome::Refused("pas de scène « Inconnue »".to_owned()),
                _ => Outcome::Done("fait".to_owned()),
            }
        }
    }

    fn ask(line: &str) -> (Option<Value>, Vec<Request>) {
        let mut stand = Stand::default();
        let answer = answer(line, &mut stand);
        (answer, stand.asked)
    }

    #[test]
    fn notifications_are_never_answered() {
        assert_eq!(ask(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).0, None);
        assert_eq!(ask(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":3}}"#).0, None);
        assert_eq!(ask(r#"{"jsonrpc":"2.0","id":4,"result":{}}"#).0, None, "an answer to us");
    }

    #[test]
    fn initialize_agrees_on_a_version_and_offers_tools() {
        let (answer, _) = ask(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"claude"}}}"#);
        let answer = answer.unwrap();
        assert_eq!(answer["id"], 1);
        assert_eq!(answer["result"]["protocolVersion"], "2025-06-18");
        assert!(answer["result"]["capabilities"]["tools"].is_object());
        let (answer, _) = ask(r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#);
        assert_eq!(answer.unwrap()["result"]["protocolVersion"], VERSIONS[0]);
    }

    #[test]
    fn a_tool_call_reaches_softlight() {
        let (answer, asked) = ask(r#"{"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"set_master","arguments":{"level":0.4}}}"#);
        let answer = answer.unwrap();
        assert_eq!(answer["result"]["isError"], false);
        assert_eq!(answer["result"]["content"][0]["text"], "fait");
        assert_eq!(asked, vec![Request::SetMaster { level: 0.4 }]);
    }

    #[test]
    fn a_forgotten_parameter_never_reaches_softlight() {
        for call in [r#"{"name":"launch_scene","arguments":{}}"#, r#"{"name":"set_video","arguments":{}}"#, r#"{"name":"toggle_cue"}"#] {
            let (answer, asked) = ask(&format!(r#"{{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{call}}}"#));
            let answer = answer.unwrap();
            assert_eq!(answer["result"]["isError"], true, "{call}");
            assert!(answer["result"]["content"][0]["text"].as_str().unwrap().contains("paramètre manquant"), "{call}");
            assert!(asked.is_empty(), "{call}: nothing sent, no scene 0 launched");
        }
    }

    #[test]
    fn a_refusal_comes_back_as_an_error_result() {
        let (answer, _) = ask(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"launch_scene","arguments":{"scene":"Inconnue"}}}"#);
        let answer = answer.unwrap();
        assert_eq!(answer["result"]["isError"], true);
        assert!(answer["result"]["content"][0]["text"].as_str().unwrap().contains("Inconnue"));
    }

    #[test]
    fn unknown_methods_and_bad_lines_get_protocol_errors() {
        assert_eq!(ask(r#"{"jsonrpc":"2.0","id":7,"method":"resources/read"}"#).0.unwrap()["error"]["code"], -32601);
        assert_eq!(ask("pas du json").0.unwrap()["error"]["code"], -32700);
        assert_eq!(ask("[]").0.unwrap()["error"]["code"], -32600);
        assert!(ask(r#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#).0.unwrap()["result"].is_object());
    }
}
