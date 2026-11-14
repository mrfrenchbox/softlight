//! Materials and effects in ISF, the "Interactive Shader Format" used by
//! MadMapper, Resolume and VDMX: a GLSL fragment shader with a JSON header
//! that declares its settings ("INPUTS"). This module reads that header and
//! turns the shader into GLSL the graphics card can run, checked before
//! use so a mistake in a hand-written material shows a message instead of
//! crashing the show.
//!
//! Supported: one render pass; inputs of type float, color, bool, long,
//! point2D, image and event; the ISF variables TIME, TIMEDELTA,
//! RENDERSIZE, FRAMEINDEX, DATE; the macros IMG_PIXEL, IMG_NORM_PIXEL,
//! IMG_THIS_PIXEL, IMG_THIS_NORM_PIXEL, IMG_SIZE. softlight adds BEAT
//! (beats elapsed at the show's tempo) and BPM, to sync with the music.

use std::fmt::Write as _;

/// Most inputs a shader may declare.
pub const MAX_INPUTS: usize = 24;
/// Uniform slots before the inputs: TIME, TIMEDELTA, RENDERSIZE, FRAMEINDEX,
/// BEAT, BPM, DATE, and the effect mix.
pub const HEADER_SLOTS: usize = 3;
/// Most image inputs a shader may declare.
pub const MAX_IMAGES: usize = 4;

/// One setting of a shader, as declared in its header.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// Name used in the code.
    pub name: String,
    /// Name shown to the user ("LABEL", or the name).
    pub label: String,
    pub kind: InputKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputKind {
    Float { min: f32, max: f32, default: f32 },
    Color { default: [f32; 4] },
    Bool { default: bool },
    /// A choice in a list.
    Long { values: Vec<i32>, labels: Vec<String>, default: i32 },
    Point { min: [f32; 2], max: [f32; 2], default: [f32; 2] },
    Image,
    /// A momentary button.
    Event,
}

impl Input {
    /// The input's default as a value between 0 and 1 (numbers) — colours
    /// and points are handled separately.
    #[must_use]
    pub fn default_unit(&self) -> f32 {
        match &self.kind {
            InputKind::Float { min, max, default } => unit_of(*default, *min, *max),
            InputKind::Bool { default } => f32::from(u8::from(*default)),
            InputKind::Long { values, default, .. } => {
                let i = values.iter().position(|v| v == default).unwrap_or(0);
                #[allow(clippy::cast_precision_loss)] // short lists
                let u = if values.len() > 1 { i as f32 / (values.len() - 1) as f32 } else { 0.0 };
                u
            }
            InputKind::Point { min, max, default } => unit_of(default[0], min[0], max[0]),
            InputKind::Color { .. } | InputKind::Image | InputKind::Event => 0.0,
        }
    }

    /// Whether the input is shown as a 0..1 slider.
    #[must_use]
    pub const fn is_number(&self) -> bool {
        matches!(self.kind, InputKind::Float { .. } | InputKind::Long { .. } | InputKind::Bool { .. })
    }
}

fn unit_of(v: f32, min: f32, max: f32) -> f32 {
    if (max - min).abs() < f32::EPSILON { 0.0 } else { ((v - min) / (max - min)).clamp(0.0, 1.0) }
}

/// A parsed shader: what the header says, and its code.
#[derive(Debug, Clone)]
pub struct Shader {
    pub description: String,
    pub categories: Vec<String>,
    pub inputs: Vec<Input>,
    /// GLSL code after the header.
    pub code: String,
    /// Something to tell the user (unsupported parts), if any.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IsfError {
    /// No `/*{ … }*/` header at the top.
    NoHeader,
    Json(String),
    TooManyInputs,
    /// The GLSL does not compile; the message comes from the compiler.
    Glsl(String),
}

impl std::fmt::Display for IsfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoHeader => write!(f, "pas d'en-tête ISF /*{{ … }}*/ au début du fichier"),
            Self::Json(e) => write!(f, "en-tête ISF illisible : {e}"),
            Self::TooManyInputs => write!(f, "trop de réglages (maximum {MAX_INPUTS}, dont {MAX_IMAGES} images)"),
            Self::Glsl(e) => write!(f, "erreur dans le code : {e}"),
        }
    }
}

impl std::error::Error for IsfError {}

impl Shader {
    /// Reads an ISF file's text.
    pub fn parse(source: &str) -> Result<Self, IsfError> {
        let start = source.find("/*").ok_or(IsfError::NoHeader)?;
        let end = source[start..].find("*/").map(|e| start + e).ok_or(IsfError::NoHeader)?;
        let header: serde_json::Value = serde_json::from_str(source[start + 2..end].trim()).map_err(|e| IsfError::Json(e.to_string()))?;
        let text = |key: &str| header.get(key).and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let categories = header
            .get("CATEGORIES")
            .and_then(serde_json::Value::as_array)
            .map(|list| list.iter().filter_map(|c| c.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let inputs: Vec<Input> = header
            .get("INPUTS")
            .and_then(serde_json::Value::as_array)
            .map(|list| list.iter().filter_map(read_input).collect())
            .unwrap_or_default();
        let images = inputs.iter().filter(|i| i.kind == InputKind::Image).count();
        if inputs.len() > MAX_INPUTS || images > MAX_IMAGES {
            return Err(IsfError::TooManyInputs);
        }
        let passes = header.get("PASSES").and_then(serde_json::Value::as_array).map_or(0, Vec::len);
        let warning = (passes > 1).then(|| "plusieurs passes (PASSES) : seule la dernière est jouée pour l'instant".to_owned());
        Ok(Self { description: text("DESCRIPTION"), categories, inputs, code: source[end + 2..].to_owned(), warning })
    }

    /// Whether it is an effect (it reads the picture below it).
    #[must_use]
    pub fn is_filter(&self) -> bool {
        self.inputs.iter().any(|i| i.name == "inputImage" && i.kind == InputKind::Image)
    }

    /// Image inputs, in binding order.
    #[must_use]
    pub fn images(&self) -> Vec<&Input> {
        self.inputs.iter().filter(|i| i.kind == InputKind::Image).collect()
    }

    /// Full GLSL 4.50 source ready for the graphics card: the ISF variables
    /// and macros defined, the inputs read from one uniform block.
    #[must_use]
    pub fn to_glsl(&self) -> String {
        let mut out = String::from(
            "#version 450\n\
             layout(location = 0) in vec2 isf_FragNormCoord;\n\
             layout(location = 0) out vec4 softlight_FragColor;\n",
        );
        let slots = HEADER_SLOTS + self.inputs.len();
        let _ = writeln!(out, "layout(set = 0, binding = 0) uniform SoftlightInputs {{ vec4 sl[{slots}]; }};");
        out.push_str("layout(set = 0, binding = 1) uniform sampler sl_sampler;\n");
        for (i, image) in self.images().iter().enumerate() {
            let _ = writeln!(out, "layout(set = 0, binding = {}) uniform texture2D sl_tex_{};", 2 + i, image.name);
        }
        out.push_str(
            "#define TIME sl[0].x\n\
             #define TIMEDELTA sl[0].y\n\
             #define RENDERSIZE sl[0].zw\n\
             #define FRAMEINDEX int(sl[1].x)\n\
             #define BEAT sl[1].y\n\
             #define BPM sl[1].z\n\
             #define SL_MIX sl[1].w\n\
             #define DATE sl[2]\n\
             #define PASSINDEX 0\n\
             #define gl_FragColor softlight_FragColor\n\
             // ISF counts y upwards; textures and window pixels count downwards.\n\
             vec2 sl_flip(vec2 c) { return vec2(c.x, 1.0 - c.y); }\n\
             vec4 sl_FragCoordGL;\n\
             #define gl_FragCoord sl_FragCoordGL\n\
             #define main sl_user_main\n",
        );
        for (index, input) in self.inputs.iter().enumerate() {
            let slot = HEADER_SLOTS + index;
            let read = match &input.kind {
                InputKind::Float { .. } => format!("sl[{slot}].x"),
                InputKind::Color { .. } => format!("sl[{slot}]"),
                InputKind::Bool { .. } | InputKind::Event => format!("(sl[{slot}].x > 0.5)"),
                InputKind::Long { .. } => format!("int(sl[{slot}].x)"),
                InputKind::Point { .. } => format!("sl[{slot}].xy"),
                InputKind::Image => continue,
            };
            let _ = writeln!(out, "#define {} {read}", input.name);
        }
        out.push_str(&rewrite_image_macros(&strip_lines(&self.code)));
        // The real entry point: sets the ISF pixel position, runs the
        // shader, then mixes an effect with the picture below by SL_MIX.
        out.push_str(
            "\n#undef main\n#undef gl_FragCoord\n\
             void main() {\n\
             \x20   sl_FragCoordGL = vec4(gl_FragCoord.x, RENDERSIZE.y - gl_FragCoord.y, gl_FragCoord.z, gl_FragCoord.w);\n\
             \x20   sl_user_main();\n",
        );
        if self.is_filter() {
            out.push_str(
                "    vec4 sl_before = texture(sampler2D(sl_tex_inputImage, sl_sampler), sl_flip(isf_FragNormCoord));\n\
                 \x20   softlight_FragColor = mix(sl_before, softlight_FragColor, SL_MIX);\n",
            );
        }
        out.push_str("}\n");
        out
    }

    /// Checks the shader and returns the module the graphics card runs.
    pub fn compile(&self) -> Result<naga::Module, IsfError> {
        let options = naga::front::glsl::Options::from(naga::ShaderStage::Fragment);
        let module = naga::front::glsl::Frontend::default()
            .parse(&options, &self.to_glsl())
            .map_err(|e| IsfError::Glsl(first_line(&e.emit_to_string(&self.to_glsl()))))?;
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .map_err(|e| IsfError::Glsl(first_line(&e.emit_to_string(&self.to_glsl()))))?;
        Ok(module)
    }
}

fn first_line(message: &str) -> String {
    message.lines().find(|l| !l.trim().is_empty()).unwrap_or("erreur inconnue").trim().to_owned()
}

fn read_input(value: &serde_json::Value) -> Option<Input> {
    let name = value.get("NAME")?.as_str()?.to_owned();
    let label = value.get("LABEL").and_then(serde_json::Value::as_str).map_or_else(|| name.clone(), str::to_owned);
    let number = |key: &str, fallback: f32| value.get(key).and_then(serde_json::Value::as_f64).map_or(fallback, |v| {
        #[allow(clippy::cast_possible_truncation)] // shader values are f32
        let v = v as f32;
        v
    });
    let floats = |key: &str| -> Option<Vec<f32>> {
        #[allow(clippy::cast_possible_truncation)] // shader values are f32
        let list = value.get(key)?.as_array()?.iter().filter_map(serde_json::Value::as_f64).map(|v| v as f32).collect();
        Some(list)
    };
    let kind = match value.get("TYPE")?.as_str()? {
        "float" => InputKind::Float { min: number("MIN", 0.0), max: number("MAX", 1.0), default: number("DEFAULT", 0.0) },
        "color" => {
            let d = floats("DEFAULT").unwrap_or_else(|| vec![1.0, 1.0, 1.0, 1.0]);
            InputKind::Color { default: [0, 1, 2, 3].map(|i| d.get(i).copied().unwrap_or(1.0)) }
        }
        "bool" => InputKind::Bool { default: value.get("DEFAULT").is_some_and(|d| d.as_bool().unwrap_or(false) || d.as_f64().is_some_and(|v| v > 0.5)) },
        "long" => {
            #[allow(clippy::cast_possible_truncation)] // list values are small
            let values: Vec<i32> = value.get("VALUES").and_then(serde_json::Value::as_array).map_or_else(Vec::new, |l| l.iter().filter_map(serde_json::Value::as_f64).map(|v| v as i32).collect());
            let labels = value.get("LABELS").and_then(serde_json::Value::as_array).map_or_else(Vec::new, |l| l.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect());
            #[allow(clippy::cast_possible_truncation)] // list values are small
            let default = number("DEFAULT", values.first().copied().unwrap_or(0) as f32) as i32;
            InputKind::Long { values, labels, default }
        }
        "point2D" => {
            let pair = |key: &str, fallback: [f32; 2]| floats(key).filter(|l| l.len() >= 2).map_or(fallback, |l| [l[0], l[1]]);
            InputKind::Point { min: pair("MIN", [0.0, 0.0]), max: pair("MAX", [1.0, 1.0]), default: pair("DEFAULT", [0.5, 0.5]) }
        }
        "image" => InputKind::Image,
        "event" => InputKind::Event,
        _ => return None,
    };
    Some(Input { name, label, kind })
}

/// Drops lines GLSL 4.50 does not accept from old ISF code.
fn strip_lines(code: &str) -> String {
    code.lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("#version") || t.starts_with("precision "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Rewrites the ISF image macros into texture reads.
fn rewrite_image_macros(code: &str) -> String {
    let mut out = code.to_owned();
    for name in ["IMG_THIS_NORM_PIXEL", "IMG_THIS_PIXEL"] {
        out = rewrite_calls(&out, name, |args| args.first().map(|img| format!("texture(sampler2D(sl_tex_{}, sl_sampler), sl_flip(isf_FragNormCoord))", img.trim())));
    }
    out = rewrite_calls(&out, "IMG_NORM_PIXEL", |args| match args {
        [img, coord] => Some(format!("texture(sampler2D(sl_tex_{}, sl_sampler), sl_flip({}))", img.trim(), coord.trim())),
        _ => None,
    });
    out = rewrite_calls(&out, "IMG_PIXEL", |args| match args {
        [img, coord] => Some(format!("texture(sampler2D(sl_tex_{0}, sl_sampler), sl_flip(({1}) / vec2(textureSize(sampler2D(sl_tex_{0}, sl_sampler), 0))))", img.trim(), coord.trim())),
        _ => None,
    });
    rewrite_calls(&out, "IMG_SIZE", |args| args.first().map(|img| format!("vec2(textureSize(sampler2D(sl_tex_{}, sl_sampler), 0))", img.trim())))
}

/// Replaces every call `name(args…)` with `make(args)`, respecting nested
/// parentheses. Calls `make` cannot handle are left as they are.
fn rewrite_calls(code: &str, name: &str, make: impl Fn(&[String]) -> Option<String>) -> String {
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find(name) {
        let before_ok = rest[..at].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        let after = &rest[at + name.len()..];
        let open = after.trim_start();
        if !before_ok || !open.starts_with('(') {
            out.push_str(&rest[..at + name.len()]);
            rest = after;
            continue;
        }
        let inner_start = at + name.len() + (after.len() - open.len()) + 1;
        let Some((args, close)) = split_args(&rest[inner_start..]) else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..at]);
        match make(&args) {
            Some(replacement) => out.push_str(&replacement),
            None => out.push_str(&rest[at..inner_start + close + 1]),
        }
        rest = &rest[inner_start + close + 1..];
    }
    out.push_str(rest);
    out
}

/// Arguments of a call (text after its opening parenthesis), and the
/// position of its closing parenthesis.
fn split_args(text: &str) -> Option<(Vec<String>, usize)> {
    let mut depth = 0usize;
    let mut args = Vec::new();
    let mut current = String::new();
    for (i, c) in text.char_indices() {
        match c {
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' if depth == 0 => {
                args.push(current);
                return Some((args, i));
            }
            ')' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => args.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENERATOR: &str = r#"/*{
        "DESCRIPTION": "Test",
        "CATEGORIES": ["Generator"],
        "INPUTS": [
            {"NAME": "speed", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 2.0},
            {"NAME": "tint", "TYPE": "color", "DEFAULT": [1.0, 0.5, 0.0, 1.0]},
            {"NAME": "flip", "TYPE": "bool", "DEFAULT": true},
            {"NAME": "mode", "TYPE": "long", "VALUES": [0, 1, 2], "LABELS": ["A", "B", "C"], "DEFAULT": 1}
        ]
    }*/
    precision mediump float;
    void main() {
        vec2 uv = isf_FragNormCoord;
        float wave = 0.5 + 0.5 * sin(uv.x * 10.0 + TIME * speed + BEAT);
        if (flip) { wave = 1.0 - wave; }
        gl_FragColor = vec4(tint.rgb * wave * float(mode + 1) / 3.0, 1.0);
    }"#;

    const FILTER: &str = r#"/*{
        "CATEGORIES": ["Filter"],
        "INPUTS": [
            {"NAME": "inputImage", "TYPE": "image"},
            {"NAME": "amount", "TYPE": "float", "DEFAULT": 0.5}
        ]
    }*/
    void main() {
        vec4 here = IMG_THIS_PIXEL(inputImage);
        vec4 left = IMG_NORM_PIXEL(inputImage, vec2(1.0 - isf_FragNormCoord.x, isf_FragNormCoord.y));
        vec2 size = IMG_SIZE(inputImage);
        vec4 px = IMG_PIXEL(inputImage, gl_FragCoord.xy + vec2(1.0, 0.0));
        gl_FragColor = mix(here, left, amount) + px * 0.0 + vec4(size * 0.0, 0.0, 0.0);
    }"#;

    #[test]
    fn the_header_gives_every_input() {
        let shader = Shader::parse(GENERATOR).unwrap();
        assert_eq!(shader.inputs.len(), 4);
        assert_eq!(shader.inputs[0].label, "Vitesse");
        assert!((shader.inputs[0].default_unit() - 0.25).abs() < 1e-6);
        assert!(matches!(shader.inputs[1].kind, InputKind::Color { default } if default[1] == 0.5));
        assert!((shader.inputs[3].default_unit() - 0.5).abs() < 1e-6);
        assert!(!shader.is_filter());
    }

    #[test]
    fn a_generator_compiles_for_the_graphics_card() {
        let shader = Shader::parse(GENERATOR).unwrap();
        if let Err(e) = shader.compile() {
            panic!("{e}\n{}", shader.to_glsl());
        }
    }

    #[test]
    fn a_filter_with_image_macros_compiles() {
        let shader = Shader::parse(FILTER).unwrap();
        assert!(shader.is_filter());
        if let Err(e) = shader.compile() {
            panic!("{e}\n{}", shader.to_glsl());
        }
    }

    #[test]
    fn a_mistake_in_the_code_is_reported_not_crashed() {
        let broken = GENERATOR.replace("float wave", "flot wave");
        let shader = Shader::parse(&broken).unwrap();
        assert!(matches!(shader.compile(), Err(IsfError::Glsl(_))));
    }

    #[test]
    fn a_file_without_header_is_refused() {
        assert_eq!(Shader::parse("void main() {}").err(), Some(IsfError::NoHeader));
    }

    #[test]
    fn nested_calls_are_rewritten_whole() {
        let out = rewrite_calls("a = IMG_NORM_PIXEL(img, vec2(f(x), y)) + 1.0;", "IMG_NORM_PIXEL", |args| Some(format!("T[{}|{}]", args[0].trim(), args[1].trim())));
        assert_eq!(out, "a = T[img|vec2(f(x), y)] + 1.0;");
    }
}
