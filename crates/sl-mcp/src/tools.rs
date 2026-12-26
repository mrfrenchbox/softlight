//! The tools the AI is offered (`tools/list`): each one's name is the
//! type of its `Request` (`protocol.rs`), its description says what it
//! does in softlight, and its schema lists the parameters, all required
//! but `row` of `play_look`. Called by `mcp.rs`.

use serde_json::{Value, json};

/// How fixtures are named in every tool that takes `targets`.
const TARGETS: &str = "Groupes ou projecteurs, par leur nom ou leur numéro dans list_groups / list_fixtures (à partir de 1). « tous » : tous les projecteurs du show.";
/// Where the plan's places are, and when they may change: the end of
/// every plan tool's description.
macro_rules! plan_rules {
    () => {
        " Mètres depuis le coin du plateau en haut à gauche (lointain jardin), le public est en bas ; get_show_state donne la taille du plateau. Comme à la main : refusé en mode Live et pour un élément verrouillé (lui ou son groupe). Annulable par Ctrl+Z."
    };
}

/// One tool: its name, what it does, its parameters (name and schema) and
/// which are required.
struct Tool {
    name: &'static str,
    description: &'static str,
    parameters: Vec<(&'static str, Value)>,
    optional: &'static [&'static str],
}

fn tool(name: &'static str, description: &'static str, parameters: Vec<(&'static str, Value)>) -> Tool {
    Tool { name, description, parameters, optional: &[] }
}

fn targets() -> (&'static str, Value) {
    ("targets", json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "description": TARGETS }))
}

fn unit(name: &'static str, what: &str) -> (&'static str, Value) {
    (name, json!({ "type": "number", "minimum": 0, "maximum": 1, "description": what }))
}

fn text(name: &'static str, what: &str) -> (&'static str, Value) {
    (name, json!({ "type": "string", "description": what }))
}

fn metres(name: &'static str, what: &str) -> (&'static str, Value) {
    (name, json!({ "type": "number", "description": what }))
}

fn switch(what: &str) -> (&'static str, Value) {
    ("on", json!({ "type": "boolean", "description": what }))
}

/// `what`, then the x and y of a place on the plan.
fn placed(what: (&'static str, Value)) -> Vec<(&'static str, Value)> {
    vec![what, metres("x", "en mètres, de gauche (jardin) à droite (cour)"), metres("y", "en mètres, du fond (lointain) vers le public")]
}

/// The tools of the plan (`plan_rules!` ends their descriptions).
fn plan_tools() -> Vec<Tool> {
    vec![
        tool(
            "move_surface",
            concat!("Déplace une surface sur le plan : le milieu du rectangle qui l'entoure va en x, y (list_surfaces donne sa place). Sa forme, ses découpes et sa déformation la suivent.", plan_rules!()),
            placed(text("surface", "nom ou numéro de la surface (list_surfaces)")),
        ),
        tool("move_fixture", concat!("Déplace un projecteur sur le plan : son milieu va en x, y (list_fixtures donne sa place).", plan_rules!()), placed(text("fixture", "nom ou numéro du projecteur (list_fixtures)"))),
        tool(
            "turn_fixtures",
            concat!("Tourne sur le plan les projecteurs fixes (barres LED, tubes) parmi ces projecteurs ; les lyres sont laissées telles quelles.", plan_rules!()),
            vec![targets(), ("angle", json!({ "type": "number", "minimum": -180, "maximum": 180, "description": "en degrés, dans le sens des aiguilles d'une montre sur le plan ; 0 : à l'horizontale, 90 : debout" }))],
        ),
    ]
}

/// Every tool, in the order the AI sees them.
fn all() -> Vec<Tool> {
    [reading_tools(), setting_tools(), plan_tools(), playing_tools(), computer_tools(), history_tools()].into_iter().flatten().collect()
}

fn reading_tools() -> Vec<Tool> {
    vec![
        tool("get_show_state", "État du show en bref : mode (Édition/Live), master, noir d'urgence, tempo et sa source, enchaînement auto, grande timeline en place, vidéo et son, lasers, fichier du show, taille du plateau, scène en cours, cues qui jouent, nombre de projecteurs, surfaces, scènes, cues.", vec![]),
        tool("list_fixtures", "Liste des projecteurs : numéro, nom, groupe, type, patché ou non, ce qu'ils savent faire (couleur, position…), leur place sur le plan (et l'angle des projecteurs fixes), verrouillés ou non.", vec![]),
        tool("list_groups", "Liste des groupes de projecteurs et de surfaces, avec leurs membres.", vec![]),
        tool("list_scenes", "Liste des scènes, la scène en cours marquée.", vec![]),
        tool("list_cues", "Liste des cues, celles qui jouent marquées.", vec![]),
        tool("list_surfaces", "Liste des surfaces vidéo : le média, les effets, l'opacité, la fusion et le volume de chacune, sa place, sa taille et son angle sur le plan, verrouillée ou non.", vec![]),
        tool("list_timelines", "Liste des grandes timelines : numéro, nom, horloge (tempo, secondes, timecode), durée, ce qu'elle fait à la fin ; celle en place marquée, avec où elle en est (joue, en pause, en attente du temps, finie).", vec![]),
        tool("list_media", "Liste de la bibliothèque : images, vidéos, matières, effets.", vec![]),
        tool("list_looks", "Tout ce que ces projecteurs savent prendre dans le panneau Palettes : couleurs, gobos, faisceau (prisme, frost, zoom, strobe), positions toutes prêtes, mouvements au tempo, intensités, et les palettes enregistrées par l'utilisateur. À utiliser avant play_look.", vec![targets()]),
        tool("get_history", "Ce que Ctrl+Z annulerait et ce que Ctrl+Y referait.", vec![]),
    ]
}

fn setting_tools() -> Vec<Tool> {
    vec![
        tool("set_color", "Met une couleur sur des projecteurs, chacun à sa façon (mélange, ou case de roue la plus proche). Annulable par Ctrl+Z.", vec![targets(), text("color", "« #RRGGBB » ou le nom d'une couleur standard du panneau Palettes (Rouge, Bleu…)")]),
        tool("set_intensity", "Règle l'intensité de projecteurs (0 éteint, 1 plein feu). Annulable par Ctrl+Z.", vec![targets(), unit("level", "0 à 1")]),
        tool("set_attribute", "Règle un attribut précis : pan, tilt, zoom, focus, iris, frost, prisme, gobo, strobe, CTO… (0 à 1). Les projecteurs qui ne l'ont pas sont laissés tels quels. Annulable par Ctrl+Z.", vec![targets(), text("attribute", "pan, tilt, zoom, focus, iris, frost, prism, gobo, strobe, cto, color_wheel…"), unit("value", "0 à 1")]),
        Tool {
            name: "play_look",
            description: "Joue une tuile du panneau Palettes sur des projecteurs : une couleur, un gobo, un réglage de faisceau, une position, un mouvement au tempo (rejoué, il s'arrête), une intensité, ou une palette de l'utilisateur. Les noms viennent de list_looks. Annulable par Ctrl+Z.",
            parameters: vec![targets(), text("family", "Couleur, Gobo, Faisceau, Position, Mouvements ou Intensité"), text("label", "le nom de la tuile, tel que list_looks le donne"), text("row", "la ligne de la tuile, si deux tuiles ont le même nom (facultatif)")],
            optional: &["row"],
        },
        tool("stop_movements", "Arrête doucement les mouvements de ces projecteurs, d'où qu'ils viennent. Annulable par Ctrl+Z.", vec![targets()]),
        tool("release_all", "« Tout relâcher » : tous les projecteurs reviennent à la scène en cours, ce qui était réglé à la main est relâché. Annulable par Ctrl+Z.", vec![]),
        tool("set_surface_media", "Choisit ce qu'une surface joue (image, vidéo, matière), ou rien avec null. Annulable par Ctrl+Z.", vec![text("surface", "nom ou numéro de la surface (list_surfaces)"), ("media", json!({ "type": ["string", "null"], "description": "nom ou numéro du média (list_media), ou null pour rien" }))]),
        tool(
            "set_surface_effects",
            "Remplace la liste des effets posés sur le média d'une surface, dans l'ordre (liste vide : aucun effet). Annulable par Ctrl+Z.",
            vec![
                text("surface", "nom ou numéro de la surface (list_surfaces)"),
                ("effects", json!({ "type": "array", "items": { "type": "object", "properties": { "effect": { "type": "string", "description": "nom ou numéro de l'effet (list_media, section Effets)" }, "amount": { "type": "number", "minimum": 0, "maximum": 1 } }, "required": ["effect", "amount"], "additionalProperties": false } })),
            ],
        ),
        tool("set_surface_opacity", "Règle l'opacité d'une surface (0 transparente, 1 opaque). Annulable par Ctrl+Z.", vec![text("surface", "nom ou numéro de la surface (list_surfaces)"), unit("level", "0 à 1")]),
        tool("store_scene", "Enregistre ce qui joue comme une nouvelle scène, qui devient la scène en cours. Annulable par Ctrl+Z.", vec![text("name", "le nom de la scène")]),
        tool("update_scene", "Écrit ce qui joue dans la scène en cours. Annulable par Ctrl+Z.", vec![]),
        tool("create_cue", "Crée une cue avec les réglages actuels de ces projecteurs. Annulable par Ctrl+Z.", vec![text("name", "le nom de la cue"), targets()]),
        tool("set_surface_blend", "Choisit comment une surface se mélange à ce qui est dessous : Normal (elle le cache), Addition (ses couleurs s'ajoutent, son noir laisse voir dessous), Produit (ses couleurs multiplient ce qui est dessous : son blanc le laisse voir, son noir le cache) ou Écran (l'inverse : son noir laisse voir dessous, son blanc l'éclaircit). Annulable par Ctrl+Z.", vec![text("surface", "nom ou numéro de la surface (list_surfaces)"), text("mode", "Normal, Addition, Produit ou Écran")]),
        tool("set_surface_volume", "Règle le volume de la vidéo que joue une surface (0 muette, 1 son plein), sous le volume général. Annulable par Ctrl+Z.", vec![text("surface", "nom ou numéro de la surface (list_surfaces)"), unit("level", "0 à 1")]),
    ]
}

fn playing_tools() -> Vec<Tool> {
    vec![
        tool("launch_scene", "Lance une scène (fondu vers elle). Comme à la main, Ctrl+Z ne l'annule pas.", vec![text("scene", "nom ou numéro de la scène (list_scenes)")]),
        tool("go", "Go : lance la scène suivante. Comme à la main, Ctrl+Z ne l'annule pas.", vec![]),
        tool("toggle_cue", "Lance une cue, ou l'arrête si elle joue. Comme à la main, Ctrl+Z ne l'annule pas.", vec![text("cue", "nom ou numéro de la cue (list_cues)")]),
        tool("stop_all_cues", "Arrête toutes les cues qui jouent. Comme à la main, Ctrl+Z ne l'annule pas.", vec![]),
        tool("set_master", "Règle le master (0 à 1). Comme à la main, Ctrl+Z ne l'annule pas.", vec![unit("level", "0 à 1")]),
        tool("set_tempo", "Règle le tempo en BPM (20 à 300). Comme à la main, Ctrl+Z ne l'annule pas.", vec![("bpm", json!({ "type": "number", "minimum": 20, "maximum": 300 }))]),
        tool("blackout", "Déclenche le NOIR D'URGENCE : toute la lumière coupée, et l'interrupteur des lasers aussi. Seul un humain peut le lever (clavier, manette, écran), puis rallumer les lasers ; aucun outil ne le fait.", vec![]),
        tool("set_video", "Envoie les sorties vidéo sur leurs écrans (true), ou les retire (false).", vec![("on", json!({ "type": "boolean" }))]),
        tool("start_timeline", "Lance une grande timeline depuis son début, à la place de celle qui est en place. Au tempo, elle part sur la mesure suivante. Comme à la main, Ctrl+Z ne l'annule pas.", vec![text("timeline", "nom ou numéro de la grande timeline (list_timelines)")]),
        tool("pause_timeline", "Met en pause la grande timeline en place, ou la relance là où elle était. Comme à la main, Ctrl+Z ne l'annule pas.", vec![]),
        tool("stop_timeline", "Retire la grande timeline en place : ses cues s'arrêtent, ses courbes reviennent à la scène en 1 s. Comme à la main, Ctrl+Z ne l'annule pas.", vec![]),
        tool("set_auto", "Lance (true) ou arrête (false) l'enchaînement auto : les scènes se suivent toutes seules sur le tempo, dans l'ordre de la liste, tous les N temps (réglé dans le menu du tempo). Comme à la main, Ctrl+Z ne l'annule pas.", vec![switch("true : lancer, false : arrêter")]),
        tool("cut_lasers", "Coupe tous les lasers, tout de suite (l'interrupteur « Laser » de la barre du haut). Aucun outil ne les allume : seul un humain le fait, depuis l'écran.", vec![]),
    ]
}

/// This computer's preferences and the show's file.
fn computer_tools() -> Vec<Tool> {
    vec![
        tool("set_tempo_source", "Choisit d'où vient le tempo, sur cet ordinateur : Manuel (tap, BPM saisi, horloge MIDI), Son du PC (ce que joue l'ordinateur) ou Entrée son (une entrée ligne ou un micro), avec l'appareil par défaut du système. Le son est seulement écouté pour trouver le tempo, ni enregistré ni envoyé. Ctrl+Z ne l'annule pas.", vec![text("source", "Manuel, Son du PC ou Entrée son")]),
        tool("set_video_sound", "Allume (true) ou coupe (false) le son des vidéos sur cet ordinateur. Il s'entend quand la vidéo est envoyée aux écrans ; le morceau d'une grande timeline s'entend de toute façon. Ctrl+Z ne l'annule pas.", vec![switch("true : allumer, false : couper")]),
        tool("set_sound_volume", "Règle le volume général du son de cet ordinateur (vidéos et morceaux des grandes timelines), 0 à 1. Ctrl+Z ne l'annule pas.", vec![unit("level", "0 à 1")]),
        tool(
            "set_osc_link",
            "Règle le lien OSC de cet ordinateur avec MadMapper ou un autre softlight : allumé ou non, où il envoie, qui mène, ce qui est partagé (tempo, premier temps de la mesure, scènes lancées, couleur donnée à la main). Chaque paramètre est obligatoire : null le laisse tel qu'il est. L'IA n'envoie qu'à une adresse du réseau local ; le port écouté (8011 au départ) se règle à l'écran. Ctrl+Z ne l'annule pas.",
            vec![
                ("on", json!({ "type": ["boolean", "null"], "description": "true : allumer, false : éteindre, null : tel quel" })),
                ("send_to", json!({ "type": ["string", "null"], "description": "adresse du réseau local, avec ou sans port : 127.0.0.1:8010 pour MadMapper sur cet ordinateur, 192.168.1.20:8011 pour un autre softlight, en .255 pour tout le réseau ; null : tel quel" })),
                ("lead", json!({ "type": ["string", "null"], "description": "qui mène : softlight (il envoie, ce qui arrive ne change rien), l'autre (softlight suit et n'envoie rien), les deux ; null : tel quel" })),
                ("share", json!({ "type": ["array", "null"], "items": { "type": "string" }, "description": "ce qui passe, parmi tempo, premier temps, scènes, couleur ; [] : rien ; null : tel quel" })),
            ],
        ),
        tool("save_show", "Enregistre le show dans son propre fichier, comme Ctrl+S. Jamais de fenêtre de choix de fichier : un show qui n'a jamais été enregistré est refusé, l'utilisateur doit l'enregistrer une première fois lui-même.", vec![]),
    ]
}

fn history_tools() -> Vec<Tool> {
    vec![
        tool("undo", "Comme Ctrl+Z : annule la dernière étape (de l'IA ou de l'utilisateur).", vec![]),
        tool("redo", "Comme Ctrl+Y : refait l'étape annulée.", vec![]),
    ]
}

/// The tools as `tools/list` gives them.
#[must_use]
pub fn definitions() -> Value {
    let tools: Vec<Value> = all()
        .into_iter()
        .map(|t| {
            let required: Vec<&str> = t.parameters.iter().map(|(name, _)| *name).filter(|name| !t.optional.contains(name)).collect();
            let properties: serde_json::Map<String, Value> = t.parameters.into_iter().map(|(name, schema)| (name.to_owned(), schema)).collect();
            json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
            })
        })
        .collect();
    json!({ "tools": tools })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_mcp::protocol::parse_request;

    /// Arguments that make each tool's request.
    fn example(name: &str) -> Value {
        let some = || json!(["Lyres face"]);
        match name {
            "list_looks" | "stop_movements" => json!({ "targets": some() }),
            "set_color" => json!({ "targets": some(), "color": "#FF0000" }),
            "set_intensity" => json!({ "targets": some(), "level": 0.5 }),
            "set_attribute" => json!({ "targets": some(), "attribute": "pan", "value": 0.5 }),
            "play_look" => json!({ "targets": some(), "family": "Couleur", "label": "Rouge" }),
            "set_surface_media" => json!({ "surface": "Écran", "media": "Logo" }),
            "set_surface_effects" => json!({ "surface": "Écran", "effects": [{ "effect": "Flou", "amount": 0.5 }] }),
            "set_surface_opacity" => json!({ "surface": "Écran", "level": 0.5 }),
            "store_scene" => json!({ "name": "Intro" }),
            "create_cue" => json!({ "name": "Flash", "targets": some() }),
            "launch_scene" => json!({ "scene": "Intro" }),
            "toggle_cue" => json!({ "cue": "Flash" }),
            "set_master" => json!({ "level": 0.8 }),
            "set_tempo" => json!({ "bpm": 128 }),
            "set_video" => json!({ "on": true }),
            "set_surface_blend" => json!({ "surface": "Écran", "mode": "Addition" }),
            "set_surface_volume" => json!({ "surface": "Écran", "level": 0.5 }),
            "move_surface" => json!({ "surface": "Écran", "x": 10.0, "y": 2.0 }),
            "move_fixture" => json!({ "fixture": "Tube 1", "x": 4.0, "y": 6.0 }),
            "turn_fixtures" => json!({ "targets": ["Tubes"], "angle": 45.0 }),
            "start_timeline" => json!({ "timeline": "Intro" }),
            "set_auto" | "set_video_sound" => json!({ "on": true }),
            "set_tempo_source" => json!({ "source": "Son du PC" }),
            "set_sound_volume" => json!({ "level": 0.8 }),
            "set_osc_link" => json!({ "on": true, "send_to": "127.0.0.1:8010", "lead": null, "share": ["tempo", "scènes"] }),
            _ => json!({}),
        }
    }

    #[test]
    fn every_tool_is_a_request_softlight_knows() {
        let definitions = definitions();
        let tools = definitions["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 47);
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            assert!(parse_request(name, example(name)).is_ok(), "{name}: {:?}", parse_request(name, example(name)));
            assert!(!tool["description"].as_str().unwrap().is_empty());
        }
    }

    #[test]
    fn each_required_parameter_is_really_required() {
        let definitions = definitions();
        for tool in definitions["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            for required in tool["inputSchema"]["required"].as_array().unwrap() {
                let mut args = example(name);
                args.as_object_mut().unwrap().remove(required.as_str().unwrap());
                assert!(parse_request(name, args).is_err(), "{name} without {required}");
            }
        }
    }

    #[test]
    fn no_tool_lifts_the_blackout_or_touches_the_patch() {
        let definitions = definitions();
        let names: Vec<&str> = definitions["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"blackout"));
        assert!(!names.iter().any(|n| n.contains("patch") || n.contains("plan") || n.contains("set_blackout")));
        let blackout = definitions["tools"].as_array().unwrap().iter().find(|t| t["name"] == "blackout").unwrap();
        assert!(blackout["inputSchema"]["properties"].as_object().unwrap().is_empty(), "nothing to turn it off with");
    }

    #[test]
    fn the_only_laser_tool_cuts_them() {
        let definitions = definitions();
        let tools = definitions["tools"].as_array().unwrap();
        let lasers: Vec<&Value> = tools.iter().filter(|t| t["name"].as_str().unwrap().contains("laser")).collect();
        assert_eq!(lasers.len(), 1);
        assert_eq!(lasers[0]["name"], "cut_lasers");
        assert!(lasers[0]["inputSchema"]["properties"].as_object().unwrap().is_empty(), "nothing to light them with");
    }

    #[test]
    fn saving_never_names_a_file() {
        let definitions = definitions();
        let save = definitions["tools"].as_array().unwrap().iter().find(|t| t["name"] == "save_show").unwrap();
        assert!(save["inputSchema"]["properties"].as_object().unwrap().is_empty(), "only the show's own file");
    }
}
