//! Which graphics card softlight draws with, and how the window is shown
//! on it. eframe's default asks wgpu for "the most powerful" card among
//! those that can show the window; softlight picks itself, with one rule:
//! a real card always, the fastest kind first (dedicated, integrated,
//! virtual, unknown, then the processor drawing alone, "WARP" on Windows,
//! very slow), and for one kind the system's own drawing language first
//! (DirectX 12, Metal, Vulkan, then OpenGL).
//!
//! `SOFTLIGHT_GPU` forces a choice, to compare on a slow computer:
//! `dx12`, `vulkan`, `metal`, `gl`, `cpu` (the processor drawing), or a
//! part of the card's name (`intel`, `radeon`…). When nothing matches,
//! the normal choice is kept.
//!
//! How frames reach the screen is decided here too (`present_mode`: true
//! vertical sync with every drawing language, with the measures behind
//! it), and what softlight starts with on the card it got
//! (`start_settings`: lighter when the processor draws alone).
//!
//! `wgpu_options` is read once by `main`; the choice runs once, on the main
//! thread, when eframe opens the window. `DesignApp::new` reads
//! `start_settings` once the card is known. The French names are read by
//! the Performances window (`perf_window.rs`).

use std::sync::Arc;

use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;

/// The environment variable that forces a card or a drawing language.
pub const FORCE_VAR: &str = "SOFTLIGHT_GPU";

/// Frames the graphics card may hold before showing them. 2 lets the
/// processor prepare the next frame while the card still draws this one:
/// on a weak card, CPU and GPU times overlap instead of adding up (with 1,
/// each frame costs their sum). It costs at most one frame of picture
/// delay (17 ms at 60 Hz); the DMX does not wait for the screen.
pub const FRAME_LATENCY: u32 = 2;

/// The frame cap softlight starts with when the processor draws alone.
pub const SOFTWARE_FPS: u32 = 30;

/// What the status bar says while the processor draws alone.
pub const SOFTWARE_WARNING: &str = "Carte graphique logicielle : affichage allégé. Installe le pilote de ta carte.";

/// The drawing languages, by preference for one kind of card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Dx12,
    Metal,
    Vulkan,
    Gl,
    /// WebGPU or the test-only "noop" backend.
    Other,
}

/// What `SOFTLIGHT_GPU` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wish {
    /// One drawing language.
    Api(Api),
    /// The processor drawing (WARP, llvmpipe…).
    Software,
    /// A card whose name contains this text (lowercase).
    Name(String),
}

/// One card as wgpu lists it, reduced to what the choice reads.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub kind: wgpu::DeviceType,
    pub api: Api,
    pub name: &'a str,
}

impl Api {
    /// Every drawing language softlight can end up with.
    pub const ALL: [Self; 5] = [Self::Dx12, Self::Metal, Self::Vulkan, Self::Gl, Self::Other];

    /// The language wgpu calls `backend`.
    #[must_use]
    pub const fn of(backend: wgpu::Backend) -> Self {
        match backend {
            wgpu::Backend::Dx12 => Self::Dx12,
            wgpu::Backend::Metal => Self::Metal,
            wgpu::Backend::Vulkan => Self::Vulkan,
            wgpu::Backend::Gl => Self::Gl,
            wgpu::Backend::Noop | wgpu::Backend::BrowserWebGpu => Self::Other,
        }
    }
}

/// Reads `SOFTLIGHT_GPU`'s text: a language, `cpu`, or a part of a name.
/// Empty text asks nothing.
#[must_use]
pub fn parse_wish(text: &str) -> Option<Wish> {
    let text = text.trim().to_lowercase();
    let wish = match text.as_str() {
        "" => return None,
        "dx12" | "d3d12" | "directx" | "directx12" => Wish::Api(Api::Dx12),
        "vulkan" | "vk" => Wish::Api(Api::Vulkan),
        "metal" => Wish::Api(Api::Metal),
        "gl" | "opengl" | "gles" => Wish::Api(Api::Gl),
        "cpu" | "warp" | "logiciel" | "software" => Wish::Software,
        _ => Wish::Name(text),
    };
    Some(wish)
}

/// The wish read from the environment, if any.
#[must_use]
pub fn wish_from_env() -> Option<Wish> {
    std::env::var(FORCE_VAR).ok().as_deref().and_then(parse_wish)
}

/// Lower is better: the kind of card first, then the language.
#[must_use]
pub const fn rank(kind: wgpu::DeviceType, api: Api) -> (u8, u8) {
    let kind = match kind {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::Cpu => 4,
    };
    let api = match api {
        Api::Dx12 | Api::Metal => 0,
        Api::Vulkan => 1,
        Api::Gl => 2,
        Api::Other => 3,
    };
    (kind, api)
}

/// Whether a card answers the wish.
fn answers(candidate: &Candidate<'_>, wish: &Wish) -> bool {
    match wish {
        Wish::Api(api) => candidate.api == *api,
        Wish::Software => candidate.kind == wgpu::DeviceType::Cpu,
        Wish::Name(part) => candidate.name.to_lowercase().contains(part.as_str()),
    }
}

/// Whether the card softlight ended up drawing with answers the wish. It
/// does not when no card matched: the normal choice was kept, and the
/// Performances window says the variable had no effect.
#[must_use]
pub fn wish_answered(wish: &Wish, kind: wgpu::DeviceType, backend: wgpu::Backend, name: &str) -> bool {
    answers(&Candidate { kind, api: Api::of(backend), name }, wish)
}

/// The card to draw with, as an index in `candidates`: the best ranked
/// among those answering the wish, or among all when none answers (or no
/// wish). Ties keep wgpu's order. `None` only when the list is empty.
#[must_use]
pub fn choose(candidates: &[Candidate<'_>], wish: Option<&Wish>) -> Option<usize> {
    let best = |keep: &dyn Fn(&Candidate<'_>) -> bool| {
        candidates.iter().enumerate().filter(|(_, c)| keep(c)).min_by_key(|(_, c)| rank(c.kind, c.api)).map(|(i, _)| i)
    };
    wish.and_then(|wish| best(&|c| answers(c, wish))).or_else(|| best(&|_| true))
}

/// How frames reach the screen with the drawing language `api`: true
/// vertical sync (`Fifo`) with all of them. A projection must never tear,
/// and with `Fifo` every frame is shown once, for one whole refresh.
///
/// Several windows (the régie and one per output) do not add their waits
/// with it. Measured on an RTX 3070 with softlight in front, without a
/// frame cap: three windows at 323 frames per second on a 360 Hz desktop
/// (361 for one window); two outputs full screen on two 60 Hz screens, 61
/// frames per second for everything (30 if the waits added up). At the
/// cap of 60: 60 with 1, 2 and 3 outputs.
///
/// What did divide the pace by the number of windows (30, 20, 15 frames
/// per second with 1, 2, 3 outputs) was softlight not being the program in
/// front, on a driver set to hold background programs to 60 frames per
/// second for all their windows together; `Mailbox` and `Immediate` were
/// held exactly the same, on DirectX 12 and on Vulkan
/// (`perf_window::BEHIND_ADVICE`).
#[must_use]
pub const fn present_mode(api: Api) -> wgpu::PresentMode {
    match api {
        // `Mailbox` exists here (no wait, no tearing), but it gains
        // nothing (see above) and softlight's own frame cap, a timer, would
        // then drift against the screen: a frame shown twice or dropped
        // every few seconds, visible on a slow pan.
        Api::Dx12 | Api::Vulkan => wgpu::PresentMode::Fifo,
        // Metal has `Fifo` and `Immediate` only, and `Immediate` can tear.
        Api::Metal => wgpu::PresentMode::Fifo,
        // OpenGL drivers promise nothing else; `Other` is no real card.
        Api::Gl | Api::Other => wgpu::PresentMode::Fifo,
    }
}

/// The way of showing frames softlight gives eframe. eframe wants it before
/// the card is chosen and uses it for every window (egui-wgpu 0.36 has one
/// setting for all of them, and eframe 0.36 no working way to change it
/// once the windows exist): the one every drawing language wants
/// (`present_mode`). Should they ever differ, `Fifo`, the only one wgpu
/// promises on every card: asking a card for one it lacks stops the
/// program when the window is set up.
#[must_use]
pub fn shared_present_mode() -> wgpu::PresentMode {
    let mut wanted = Api::ALL.into_iter().map(present_mode);
    let first = wanted.next().unwrap_or(wgpu::PresentMode::Fifo);
    if wanted.all(|mode| mode == first) { first } else { wgpu::PresentMode::Fifo }
}

/// What softlight starts with on the kind of card it draws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartSettings {
    /// The picture quality every show starts with (changed in the output
    /// inspector).
    pub quality: crate::render::Quality,
    /// The frame cap at launch (changed in the status bar).
    pub fps_limit: Option<u32>,
    /// What the status bar says for as long as softlight runs, if anything.
    pub warning: Option<&'static str>,
}

/// The settings softlight starts with on a card of `kind`. When the
/// processor draws alone (no driver for the real card: WARP, llvmpipe),
/// every pixel costs: pictures start at « Légère » and the cap at
/// `SOFTWARE_FPS`, and the status bar says why. The user can still choose
/// otherwise. Any real card starts as usual.
#[must_use]
pub const fn start_settings(kind: wgpu::DeviceType) -> StartSettings {
    match kind {
        wgpu::DeviceType::Cpu => StartSettings { quality: crate::render::Quality::Draft, fps_limit: Some(SOFTWARE_FPS), warning: Some(SOFTWARE_WARNING) },
        _ => StartSettings { quality: crate::render::Quality::Sharp, fps_limit: Some(crate::DEFAULT_FPS), warning: None },
    }
}

/// eframe's graphics settings for softlight: the card chosen by `choose`
/// (only among cards that can show the window, when that is known), true
/// vertical sync (`SHARED_PRESENT_MODE`: never torn, supported everywhere)
/// and `FRAME_LATENCY`. No multisampling, depth or stencil buffer: eframe's
/// defaults (0), egui smooths its own edges.
#[must_use]
pub fn wgpu_options() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.device_descriptor = Arc::new(device_descriptor);
    let wish = wish_from_env();
    setup.native_adapter_selector = Some(Arc::new(move |adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| {
        select(adapters, surface, wish.as_ref())
    }));
    WgpuConfiguration {
        surface: SurfaceConfig { present_mode: shared_present_mode(), desired_maximum_frame_latency: Some(FRAME_LATENCY) },
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..WgpuConfiguration::default()
    }
}

/// What softlight asks of the card chosen: what eframe asks, and the
/// textures HAP videos are made of when the card has them.
#[must_use]
pub fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    let usual = (WgpuSetupCreateNew::without_display_handle().device_descriptor)(adapter);
    wgpu::DeviceDescriptor { required_features: usual.required_features | video_textures(adapter.features()), ..usual }
}

/// The block-compressed textures of HAP videos (BC1 to BC7), among what a
/// card has. Asked for only when the card has them: any card is opened
/// without (a HAP video is then unpacked by the processor).
#[must_use]
pub const fn video_textures(has: wgpu::Features) -> wgpu::Features {
    has.intersection(wgpu::Features::TEXTURE_COMPRESSION_BC)
}

/// The selector eframe calls with every card wgpu found.
fn select(adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>, wish: Option<&Wish>) -> Result<wgpu::Adapter, String> {
    let shows = |a: &&wgpu::Adapter| surface.is_none_or(|s| a.is_surface_supported(s));
    let mut usable: Vec<&wgpu::Adapter> = adapters.iter().filter(shows).collect();
    if usable.is_empty() {
        // None says it can show the window: try anyway rather than stop.
        usable = adapters.iter().collect();
    }
    let infos: Vec<wgpu::AdapterInfo> = usable.iter().map(|a| a.get_info()).collect();
    let candidates: Vec<Candidate<'_>> = infos.iter().map(|i| Candidate { kind: i.device_type, api: Api::of(i.backend), name: &i.name }).collect();
    choose(&candidates, wish)
        .and_then(|index| usable.get(index))
        .map(|adapter| (*adapter).clone())
        .ok_or_else(|| "aucune carte graphique trouvée".to_owned())
}

/// The kind of card, in French, for the Performances window.
#[must_use]
pub const fn kind_label(kind: wgpu::DeviceType) -> &'static str {
    match kind {
        wgpu::DeviceType::DiscreteGpu => "dédiée",
        wgpu::DeviceType::IntegratedGpu => "intégrée",
        wgpu::DeviceType::VirtualGpu => "virtuelle",
        wgpu::DeviceType::Cpu => "logicielle (le processeur dessine : très lent)",
        wgpu::DeviceType::Other => "inconnue",
    }
}

/// The drawing language, as its makers name it.
#[must_use]
pub const fn backend_label(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Dx12 => "DirectX 12",
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        wgpu::Backend::Noop => "aucun",
    }
}

/// How frames reach the screen, in French.
#[must_use]
pub const fn present_label(mode: wgpu::PresentMode) -> &'static str {
    match mode {
        wgpu::PresentMode::Fifo => "synchro verticale (Fifo, sans déchirure)",
        wgpu::PresentMode::FifoRelaxed => "synchro verticale souple (FifoRelaxed)",
        wgpu::PresentMode::AutoVsync => "synchro verticale (auto)",
        wgpu::PresentMode::AutoNoVsync => "sans synchro (auto)",
        wgpu::PresentMode::Immediate => "sans synchro (Immediate, peut déchirer)",
        wgpu::PresentMode::Mailbox => "sans attente (Mailbox)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Quality;
    use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other, VirtualGpu};

    fn card(kind: wgpu::DeviceType, api: Api, name: &str) -> Candidate<'_> {
        Candidate { kind, api, name }
    }

    #[test]
    fn a_real_card_is_always_preferred_to_the_processor() {
        let list = [card(Cpu, Api::Dx12, "Microsoft Basic Render Driver"), card(IntegratedGpu, Api::Gl, "Intel(R) HD Graphics 4600")];
        assert_eq!(choose(&list, None), Some(1));
        let only_warp = [card(Cpu, Api::Dx12, "Microsoft Basic Render Driver")];
        assert_eq!(choose(&only_warp, None), Some(0), "the processor when nothing else exists");
        assert_eq!(choose(&[], None), None);
    }

    #[test]
    fn kinds_go_dedicated_integrated_virtual_unknown_software() {
        let list = [card(Cpu, Api::Vulkan, "llvmpipe"), card(Other, Api::Gl, "x"), card(VirtualGpu, Api::Vulkan, "v"), card(IntegratedGpu, Api::Vulkan, "i"), card(DiscreteGpu, Api::Gl, "d")];
        assert_eq!(choose(&list, None), Some(4));
        assert_eq!(choose(&list[..4], None), Some(3));
        assert_eq!(choose(&list[..3], None), Some(2));
        assert_eq!(choose(&list[..2], None), Some(1));
    }

    #[test]
    fn for_one_kind_directx_or_metal_then_vulkan_then_opengl() {
        let list = [card(IntegratedGpu, Api::Gl, "Intel"), card(IntegratedGpu, Api::Vulkan, "Intel"), card(IntegratedGpu, Api::Dx12, "Intel")];
        assert_eq!(choose(&list, None), Some(2));
        assert_eq!(choose(&list[..2], None), Some(1));
        let mac = [card(IntegratedGpu, Api::Metal, "Apple M2")];
        assert_eq!(choose(&mac, None), Some(0));
    }

    #[test]
    fn the_wish_picks_among_matching_cards_else_the_normal_choice() {
        let list = [card(Cpu, Api::Dx12, "Microsoft Basic Render Driver"), card(IntegratedGpu, Api::Vulkan, "AMD Radeon(TM) Graphics"), card(IntegratedGpu, Api::Dx12, "AMD Radeon(TM) Graphics")];
        assert_eq!(choose(&list, Some(&Wish::Software)), Some(0));
        assert_eq!(choose(&list, Some(&Wish::Api(Api::Vulkan))), Some(1));
        assert_eq!(choose(&list, Some(&Wish::Name("radeon".into()))), Some(2));
        assert_eq!(choose(&list, Some(&Wish::Api(Api::Gl))), Some(2), "no OpenGL card: normal choice");
    }

    #[test]
    fn a_wish_no_card_matched_is_known_from_the_card_chosen() {
        let chosen = (IntegratedGpu, wgpu::Backend::Dx12, "AMD Radeon(TM) Graphics");
        let answered = |wish: &Wish| wish_answered(wish, chosen.0, chosen.1, chosen.2);
        assert!(answered(&Wish::Api(Api::Dx12)));
        assert!(answered(&Wish::Name("radeon".into())));
        assert!(!answered(&Wish::Api(Api::Gl)), "no OpenGL card: the variable had no effect");
        assert!(!answered(&Wish::Software));
        assert!(!answered(&Wish::Name("nvidia".into())));
    }

    #[test]
    fn the_variable_reads_languages_software_and_names() {
        assert_eq!(parse_wish("DX12"), Some(Wish::Api(Api::Dx12)));
        assert_eq!(parse_wish(" vulkan "), Some(Wish::Api(Api::Vulkan)));
        assert_eq!(parse_wish("opengl"), Some(Wish::Api(Api::Gl)));
        assert_eq!(parse_wish("metal"), Some(Wish::Api(Api::Metal)));
        assert_eq!(parse_wish("cpu"), Some(Wish::Software));
        assert_eq!(parse_wish("WARP"), Some(Wish::Software));
        assert_eq!(parse_wish("Intel"), Some(Wish::Name("intel".into())));
        assert_eq!(parse_wish("  "), None);
    }

    #[test]
    fn the_options_keep_vertical_sync_and_two_frames_of_latency() {
        let options = wgpu_options();
        assert_eq!(options.surface.present_mode, wgpu::PresentMode::Fifo);
        assert_eq!(options.surface.desired_maximum_frame_latency, Some(FRAME_LATENCY));
        let WgpuSetup::CreateNew(setup) = options.wgpu_setup else { panic!("a new setup") };
        assert!(setup.native_adapter_selector.is_some());
    }

    #[test]
    fn the_textures_of_hap_videos_are_asked_for_when_the_card_has_them() {
        use wgpu::Features;
        let bc = Features::TEXTURE_COMPRESSION_BC;
        assert_eq!(video_textures(bc | Features::TEXTURE_COMPRESSION_ASTC), bc);
        assert_eq!(video_textures(Features::TEXTURE_COMPRESSION_ASTC), Features::empty(), "an older Mac");
        assert_eq!(video_textures(Features::empty()), Features::empty());
    }

    /// Whether a way of showing frames can cut a picture in two on the
    /// screen: no wait for the refresh, or none for a late frame.
    fn can_tear(mode: wgpu::PresentMode) -> bool {
        matches!(mode, wgpu::PresentMode::Immediate | wgpu::PresentMode::AutoNoVsync | wgpu::PresentMode::FifoRelaxed)
    }

    #[test]
    fn no_drawing_language_gets_a_way_of_showing_frames_that_tears() {
        for api in Api::ALL {
            assert!(!can_tear(present_mode(api)), "{api:?}: a projection must never tear");
        }
        // Metal has no Mailbox: only Fifo or Immediate.
        assert_eq!(present_mode(Api::Metal), wgpu::PresentMode::Fifo);
        assert!(!can_tear(shared_present_mode()));
    }

    #[test]
    fn every_drawing_language_gets_the_way_given_before_the_card_is_known() {
        // eframe wants one way for every window, before the card is chosen:
        // a language that wanted another one would need its own path.
        for api in Api::ALL {
            assert_eq!(present_mode(api), shared_present_mode(), "{api:?}");
        }
        // The only way every card and system has: an unknown one would
        // stop softlight when the window is set up.
        assert_eq!(shared_present_mode(), wgpu::PresentMode::Fifo);
        assert_eq!(wgpu_options().surface.present_mode, shared_present_mode());
        // `ALL` lists every language once.
        for backend in [wgpu::Backend::Dx12, wgpu::Backend::Metal, wgpu::Backend::Vulkan, wgpu::Backend::Gl, wgpu::Backend::Noop] {
            assert_eq!(Api::ALL.iter().filter(|api| **api == Api::of(backend)).count(), 1, "{backend:?}");
        }
    }

    #[test]
    fn the_processor_drawing_starts_light_and_says_so() {
        let software = start_settings(Cpu);
        assert_eq!(software.quality, Quality::Draft, "« Légère »");
        assert_eq!(software.fps_limit, Some(SOFTWARE_FPS));
        assert_eq!(software.warning, Some(SOFTWARE_WARNING));
        assert!(crate::bars::FPS_LIMITS.contains(&software.fps_limit), "the cap's menu shows it chosen");
        let cap = software.fps_limit.unwrap_or(0);
        assert!((crate::frame_pace::MIN_FPS..crate::DEFAULT_FPS).contains(&cap), "{cap}: a real cap, lower than the usual one");
    }

    #[test]
    fn a_real_card_starts_with_the_usual_settings_and_no_warning() {
        for kind in [DiscreteGpu, IntegratedGpu, VirtualGpu, Other] {
            let usual = start_settings(kind);
            assert_eq!(usual, StartSettings { quality: Quality::Sharp, fps_limit: Some(crate::DEFAULT_FPS), warning: None }, "{kind:?}");
        }
        // What every show starts with when the card is not known.
        assert_eq!(start_settings(Other).quality, crate::model::Show::empty(std::path::Path::new("pas-de-materiaux")).render_quality);
    }
}
