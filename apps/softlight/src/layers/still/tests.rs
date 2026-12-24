//! Tests of the keep-or-draw rules (`still.rs`): what gives a picture a
//! fingerprint, what changes it and what leaves it alone, and the small
//! rules around it. No graphics card here (`gpu_tests.rs` has those).

use std::sync::Arc;
use std::time::SystemTime;

use egui::{Color32, Pos2};

use super::*;
use crate::media::Origin;
use crate::picture_fit::Fit;
use crate::state::{Adjust, ParamKey, Value};
use crate::surfaces::{Shape, Surface};

const SIZE: (u32, u32) = (1280, 720);
const DECODED: ImageState = ImageState { size: (800, 600), version: 1 };

/// A quad `width` by `height` metres.
fn quad(width: f32, height: f32) -> Shape {
    Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(width, 0.0), Pos2::new(width, height), Pos2::new(0.0, height)])
}

/// Computes the show's output again after an edit.
fn refresh(show: &mut Show) {
    let now = show.now;
    show.update(now);
}

/// Adds a 4 × 3 m surface that plays the library entry `media`.
fn add_surface_playing(show: &mut Show, media: usize) -> usize {
    show.add_surface(Surface::new("Écran", quad(4.0, 3.0)));
    let index = show.surfaces.len() - 1;
    show.set_surface_media(index, media);
    refresh(show);
    index
}

/// An empty show with one surface that plays the built-in `name`.
fn show_playing(name: &str) -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let media = show.find_media(name).unwrap();
    add_surface_playing(&mut show, media);
    show
}

/// An empty show with one surface that plays the file `path`.
fn show_playing_file(path: &str) -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.library.push(crate::media::from_file(Path::new(path)).unwrap());
    let media = show.library.len() - 1;
    add_surface_playing(&mut show, media);
    show
}

/// The fingerprint of surface `index`, every image decoded as `DECODED`.
fn print(show: &Show, index: usize) -> Option<Fingerprint> {
    surface_fingerprint(show, index, SIZE, &Internal::new(), &mut |_| Some(DECODED))
}

/// The fingerprint of « Couleur unie » on a surface, after `edit`.
fn after(edit: impl FnOnce(&mut Show)) -> Option<Fingerprint> {
    let mut show = show_playing("Couleur unie");
    edit(&mut show);
    refresh(&mut show);
    print(&show, 0)
}

/// Adds the built-in effect `name` to surface 0, at `amount`.
fn add_effect(show: &mut Show, name: &str, amount: f32) -> usize {
    let effect = show.find_media(name).unwrap();
    show.live.edit_effects(Setting::SurfaceEffects(0), |list| list.push(crate::state::EffectSlot { media: effect, amount }));
    effect
}

/// Reloads the shader of library entry `media` as another version of
/// the same text, read at `modified`.
fn reload(show: &mut Show, media: usize, version: u64, modified: Option<SystemTime>) {
    let name = show.library[media].name.clone();
    let (origin, text) = crate::builtin_shaders::BUILTIN.iter().copied().find(|(n, _)| *n == name).unwrap();
    show.library[media].source = Source::Shader(Arc::new(ShaderSource::new(Origin::BuiltIn(origin), text.to_owned(), version, modified)));
}

/// A list of edits of a show, each with what it changes.
type Edits = Vec<(&'static str, Box<dyn Fn(&mut Show)>)>;

/// Sets `setting` in the live state.
fn set(show: &mut Show, setting: Setting, value: Value) {
    show.live.set(setting, value);
}

/// The library index of « Couleur unie ».
fn solid(show: &Show) -> usize {
    show.find_media("Couleur unie").unwrap()
}

#[test]
fn a_picture_that_does_not_read_the_clock_has_a_fingerprint() {
    assert!(print(&show_playing("Couleur unie"), 0).is_some());
    assert!(print(&show_playing_file("logo.png"), 0).is_some(), "an image file");
    assert_eq!(print(&show_playing("Couleur unie"), 0), print(&show_playing("Couleur unie"), 0), "the same inputs, the same number");
}

#[test]
fn a_picture_that_moves_has_no_fingerprint() {
    assert_eq!(print(&show_playing("Plasma"), 0), None, "follows the beat");
    assert_eq!(print(&show_playing("Caméra USB"), 0), None, "follows the time");
    let mut with_moving_effect = show_playing_file("logo.png");
    add_effect(&mut with_moving_effect, "Teinte", 0.5);
    refresh(&mut with_moving_effect);
    assert_eq!(print(&with_moving_effect, 0), None, "one effect on the beat is enough");
}

#[test]
fn a_live_input_always_counts_as_moving() {
    // Today's live inputs are simulated by shaders; a real one will
    // bring pictures from outside, whatever its code reads.
    let text = "/*{ \"CATEGORIES\": [\"Live\"] }*/\nvoid main() { gl_FragColor = vec4(1.0); }";
    let source = ShaderSource::new(Origin::BuiltIn("direct"), text.to_owned(), 0, None);
    assert!(!source.reads_clock(), "its code alone would be still");
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.library.push(Media::from_shader("Direct", source));
    let live = show.library.len() - 1;
    assert_eq!(show.library[live].category, Category::Live);
    add_surface_playing(&mut show, live);
    assert_eq!(print(&show, 0), None);
    assert_eq!(whole(&show.library[live], &Params::default(), &Internal::new()), None);
}

#[test]
fn nothing_is_kept_for_a_surface_that_plays_nothing_or_an_image_not_decoded() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.add_surface(Surface::new("Vide", quad(4.0, 3.0)));
    refresh(&mut show);
    assert_eq!(print(&show, 0), None, "no media");
    assert_eq!(print(&show, 7), None, "no such surface");
    let image = show_playing_file("logo.png");
    assert_eq!(surface_fingerprint(&image, 0, SIZE, &Internal::new(), &mut |_| None), None, "not decoded yet");
}

#[test]
fn the_fingerprint_changes_with_everything_the_picture_depends_on() {
    let base = after(|_| {});
    assert!(base.is_some());
    let cases: Edits = vec![
        ("a number set on the surface", Box::new(|show: &mut Show| set(show, Setting::SurfaceParam(0, ParamKey::of(1)), Value::Number(0.25)))),
        ("a colour set on the surface", Box::new(|show: &mut Show| set(show, Setting::SurfaceParam(0, ParamKey::of(0)), Value::Color(Color32::RED)))),
        ("a number set on the media", Box::new(|show: &mut Show| {
            let media = solid(show);
            set(show, Setting::MediaParam(media, ParamKey::of(1)), Value::Number(0.25));
        })),
        ("another media", Box::new(|show: &mut Show| {
            show.library.push(crate::media::from_file(Path::new("logo.png")).unwrap());
            let image = show.library.len() - 1;
            show.set_surface_media(0, image);
        })),
        ("an effect", Box::new(|show: &mut Show| {
            add_effect(show, "Inverser", 0.5);
        })),
        ("the colour correction", Box::new(|show: &mut Show| set(show, Setting::SurfaceAdjust(0, Adjust::Brightness), Value::Number(0.8)))),
        ("the picture's zoom", Box::new(|show: &mut Show| show.surfaces[0].frame.zoom = 2.0)),
        ("the picture's turn", Box::new(|show: &mut Show| show.surfaces[0].frame.rotation = 90.0)),
        ("the picture's shift", Box::new(|show: &mut Show| show.surfaces[0].frame.offset.x = 0.25)),
        ("the picture's fit", Box::new(|show: &mut Show| show.surfaces[0].frame.fit = Fit::Fill)),
        ("the surface's shape", Box::new(|show: &mut Show| show.surfaces[0].shape = quad(4.0, 2.0))),
        ("the shader reloaded", Box::new(|show: &mut Show| {
            let media = solid(show);
            reload(show, media, 1, None);
        })),
        ("the shader's file date", Box::new(|show: &mut Show| {
            let media = solid(show);
            reload(show, media, 0, Some(SystemTime::UNIX_EPOCH));
        })),
    ];
    for (what, edit) in cases {
        let changed = after(edit);
        assert!(changed.is_some(), "{what}: still a still picture");
        assert_ne!(changed, base, "{what} must change the fingerprint");
    }
    let show = show_playing("Couleur unie");
    let smaller = surface_fingerprint(&show, 0, (640, 360), &Internal::new(), &mut |_| Some(DECODED));
    assert!(smaller.is_some() && smaller != base, "the picture's size");
}

#[test]
fn the_fingerprint_changes_with_each_effect_s_settings_amount_and_order() {
    // Each case: the effects of the surface in order, then the setting
    // given to « Luminosité » if any.
    let with = |effects: &[(&str, f32)], gain: Option<f32>| {
        after(|show: &mut Show| {
            for (name, amount) in effects {
                let effect = add_effect(show, name, *amount);
                if let Some(gain) = gain.filter(|_| *name == "Luminosité") {
                    set(show, Setting::MediaParam(effect, ParamKey::of(1)), Value::Number(gain));
                }
            }
        })
    };
    let base = with(&[("Luminosité", 0.5)], None);
    let stronger = with(&[("Luminosité", 0.75)], None);
    let set_higher = with(&[("Luminosité", 0.5)], Some(0.9));
    let other = with(&[("Inverser", 0.5)], None);
    let two = with(&[("Luminosité", 0.5), ("Inverser", 0.5)], None);
    let swapped = with(&[("Inverser", 0.5), ("Luminosité", 0.5)], None);
    let all = [base, stronger, set_higher, other, two, swapped];
    for (index, one) in all.iter().enumerate() {
        assert!(one.is_some(), "case {index} is still");
        assert!(!all[..index].contains(one), "case {index} must differ from the ones before");
    }
}

#[test]
fn the_fingerprint_of_an_image_follows_its_file_and_its_decoded_picture() {
    let show = show_playing_file("logo.png");
    let with = |show: &Show, state: ImageState| surface_fingerprint(show, 0, SIZE, &Internal::new(), &mut |_| Some(state));
    let base = with(&show, DECODED);
    assert!(base.is_some());
    assert_ne!(with(&show, ImageState { version: 2, ..DECODED }), base, "decoded again");
    assert_ne!(with(&show, ImageState { size: (600, 800), ..DECODED }), base, "another size");
    assert_ne!(with(&show_playing_file("fond.png"), DECODED), base, "another file");
    let mut asked = Vec::new();
    let _ = surface_fingerprint(&show, 0, SIZE, &Internal::new(), &mut |path| {
        asked.push(path.to_path_buf());
        Some(DECODED)
    });
    assert_eq!(asked, [Path::new("logo.png")], "the image is asked for by its path, once");
}

#[test]
fn what_the_picture_does_not_depend_on_leaves_the_fingerprint_alone() {
    let base = after(|_| {});
    let cases: Edits = vec![
        ("the time", Box::new(|show: &mut Show| {
            let later = show.now + 5.0;
            show.update(later);
        })),
        ("the tempo", Box::new(|show: &mut Show| show.bpm = 174.0)),
        ("the opacity (applied when the surface is drawn)", Box::new(|show: &mut Show| set(show, Setting::SurfaceOpacity(0), Value::Number(0.5)))),
        ("the master and the blackout", Box::new(|show: &mut Show| (show.master, show.blackout) = (0.3, true))),
        ("the surface's name", Box::new(|show: &mut Show| show.surfaces[0].name = "Autre".to_owned())),
        ("another media's setting", Box::new(|show: &mut Show| {
            let plasma = show.find_media("Plasma").unwrap();
            set(show, Setting::MediaParam(plasma, ParamKey::of(0)), Value::Number(0.9));
        })),
        ("another surface", Box::new(|show: &mut Show| {
            let plasma = show.find_media("Plasma").unwrap();
            add_surface_playing(show, plasma);
        })),
    ];
    for (what, edit) in cases {
        assert_eq!(after(edit), base, "{what}");
    }
}

#[test]
fn a_fingerprint_stands_for_the_content_not_for_the_surface() {
    // Two surfaces playing the same: the same picture, so the same
    // number. After a surface is deleted, the one that takes its place
    // keeps a picture only if it would draw the very same one.
    let mut show = show_playing("Couleur unie");
    let solid = show.find_media("Couleur unie").unwrap();
    add_surface_playing(&mut show, solid);
    assert_eq!(print(&show, 0), print(&show, 1));
    show.live.set(Setting::SurfaceParam(1, ParamKey::of(1)), Value::Number(0.25));
    refresh(&mut show);
    let (first, second) = (print(&show, 0), print(&show, 1));
    assert_ne!(first, second);
    show.delete_surface(0);
    refresh(&mut show);
    assert_eq!(print(&show, 0), second, "the surface that moved down is known by its content");
    assert_ne!(print(&show, 0), first, "the deleted surface's picture is not kept for it");
}

/// The fingerprint of the thumbnail of a media, every image decoded.
fn whole(media: &Media, params: &Params, internal: &Internal) -> Option<Fingerprint> {
    whole_fingerprint(media, params, (96, 54), internal, &mut |_| Some(DECODED))
}

#[test]
fn a_thumbnail_is_still_for_an_image_or_a_shader_that_does_not_read_the_clock() {
    let internal = Internal::new();
    let show = Show::empty(Path::new("pas-de-materiaux"));
    let entry = |name: &str| &show.library[show.find_media(name).unwrap()];
    let solid = entry("Couleur unie");
    let base = whole(solid, &solid.defaults, &internal);
    assert!(base.is_some());
    let mut dimmed = solid.defaults;
    dimmed.values[1][0] = 0.25;
    assert_ne!(whole(solid, &dimmed, &internal), base, "its settings");
    assert_ne!(whole_fingerprint(solid, &solid.defaults, (480, 270), &internal, &mut |_| None), base, "the preview's size");
    assert_eq!(whole(entry("Plasma"), &Params::default(), &internal), None, "on the beat");
    let image = crate::media::from_file(Path::new("logo.png")).unwrap();
    let picture = whole(&image, &image.defaults, &internal);
    assert!(picture.is_some() && picture != base);
    assert_eq!(whole_fingerprint(&image, &image.defaults, (96, 54), &internal, &mut |_| None), None, "not decoded yet");
    assert_ne!(whole_fingerprint(&image, &image.defaults, (96, 54), &internal, &mut |_| Some(ImageState { version: 2, ..DECODED })), picture);
    let video = crate::media::from_file(Path::new("clip.mp4")).unwrap();
    assert!(whole(&video, &video.defaults, &internal).is_some(), "a video's preview shows one picture at a time");
}

#[test]
fn an_effect_s_thumbnail_moves_with_the_rainbow_below_it() {
    let show = Show::empty(Path::new("pas-de-materiaux"));
    let invert = &show.library[show.find_media("Inverser").unwrap()];
    assert_eq!(whole(invert, &invert.defaults, &Internal::new()), None, "the rainbow follows the beat");
    // On a picture that would not move, a clock-free effect is still.
    let still_below = Internal { rainbow: ShaderSource::new(Origin::BuiltIn("fixe"), "/*{}*/\nvoid main() { gl_FragColor = vec4(1.0); }".to_owned(), 0, None), ..Internal::new() };
    assert!(whole(invert, &invert.defaults, &still_below).is_some());
    let hue = &show.library[show.find_media("Teinte").unwrap()];
    assert_eq!(whole(hue, &hue.defaults, &still_below), None, "an effect on the beat still moves");
}

#[test]
fn a_picture_is_kept_only_when_it_is_still_and_the_very_one_kept() {
    let (a, b) = (Some(Fingerprint(1)), Some(Fingerprint(2)));
    assert!(keeps(a, a));
    assert!(!keeps(a, b), "another picture is wanted");
    assert!(!keeps(a, None), "nothing kept: hidden, just rebuilt, or never drawn");
    assert!(!keeps(None, a), "the picture wanted moves");
    assert!(!keeps(None, None), "a moving picture is never kept");
}

#[test]
fn a_drawn_picture_is_remembered_only_when_whole_and_copied_for_pixel_mapping() {
    let a = Some(Fingerprint(1));
    assert_eq!(kept_after_draw(a, true, true), a);
    assert_eq!(kept_after_draw(a, true, false), None, "no read-back copy started: drawn again, until one is");
    assert_eq!(kept_after_draw(a, false, true), None, "a pass found no room in the frame");
    assert_eq!(kept_after_draw(None, true, true), None, "a moving picture");
}

#[test]
fn an_older_read_back_copy_does_not_replace_a_newer_one() {
    assert!(is_newer(1, 0), "the first copy");
    assert!(is_newer(8, 7));
    assert!(!is_newer(7, 8), "came back after a newer one");
    assert!(!is_newer(7, 7));
}

#[test]
fn work_counts_drawn_and_kept_surfaces() {
    let mut work = Work::default();
    for done in [Done::Nothing, Done::Kept, Done::Kept, Done::Drawn] {
        work.note(done);
    }
    assert_eq!(work, Work { drawn: 1, kept: 2 });
}

/// The fingerprint of a library entry's thumbnail, every image decoded.
fn thumb(media: &Media) -> Option<Fingerprint> {
    thumbnail_fingerprint(media, &media.defaults, (96, 54), &Internal::new(), &mut |_| Some(DECODED))
}

#[test]
fn a_video_s_thumbnail_is_one_picture_of_its_file() {
    let clip = crate::media::from_file(Path::new("clip.mp4")).unwrap();
    let base = thumb(&clip);
    assert!(base.is_some(), "a still picture: not asked for again once drawn");
    assert_eq!(thumb(&clip), base, "the same for as long as the show is open, whatever happens to the file");
    let other = crate::media::from_file(Path::new("autre.mp4")).unwrap();
    assert_ne!(thumb(&other), base, "another file");
    // The large preview plays it: its own picture each time.
    assert_ne!(whole(&clip, &clip.defaults, &Internal::new()), base);
}

#[test]
fn a_video_s_thumbnail_is_asked_for_until_a_first_picture_came() {
    let clip = crate::media::from_file(Path::new("clip.mp4")).unwrap();
    let wanted = thumb(&clip);
    // Nothing decoded yet: not kept, so the next pass asks again.
    let waiting = kept_after_draw(wanted, false, true);
    assert_eq!(waiting, None);
    assert!(!keeps(wanted, waiting));
    // One picture drawn: kept, the video is not asked for any more.
    assert!(keeps(wanted, kept_after_draw(wanted, true, true)));
}

#[test]
fn a_video_that_cannot_be_read_is_tried_again_every_ten_seconds_only() {
    assert!(asks_video(None, 12.0), "never seen failing: asked for");
    // Seen failing at 12 s: left alone, so its player is retired...
    assert!(!asks_video(Some(12.0), 12.4));
    assert!(!asks_video(Some(12.0), 12.0 + VIDEO_RETRY_EVERY - 0.1));
    // ... then tried once more (the file may have finished copying).
    assert!(asks_video(Some(12.0), 12.0 + VIDEO_RETRY_EVERY));
    assert!(asks_video(Some(12.0), 3.0), "the clock went back: tried again");
    assert!((VIDEO_RETRY_EVERY - 10.0).abs() < f64::EPSILON);
}

#[test]
fn other_thumbnails_are_as_their_preview() {
    let show = Show::empty(Path::new("pas-de-materiaux"));
    let solid = &show.library[show.find_media("Couleur unie").unwrap()];
    let image = crate::media::from_file(Path::new("logo.png")).unwrap();
    let internal = Internal::new();
    for media in [solid, &image] {
        let whole = whole(media, &media.defaults, &internal);
        assert!(whole.is_some());
        assert_eq!(thumb(media), whole);
    }
    let plasma = &show.library[show.find_media("Plasma").unwrap()];
    assert_eq!(thumb(plasma), None, "a moving material's thumbnail still moves");
}

/// A live input whose code reads no clock (a real one will bring its
/// pictures from outside), added to the library: its index.
fn add_clock_free_live(show: &mut Show) -> usize {
    let text = "/*{ \"CATEGORIES\": [\"Live\"] }*/\nvoid main() { gl_FragColor = vec4(1.0); }";
    let source = ShaderSource::new(Origin::BuiltIn("direct"), text.to_owned(), 0, None);
    assert!(!source.reads_clock(), "its code alone would be still");
    show.library.push(Media::from_shader("Direct", source));
    let live = show.library.len() - 1;
    assert_eq!(show.library[live].category, Category::Live);
    live
}

#[test]
fn a_live_input_in_an_effect_slot_moves_too() {
    let mut show = show_playing("Couleur unie");
    assert!(print(&show, 0).is_some());
    let live = add_clock_free_live(&mut show);
    show.live.edit_effects(Setting::SurfaceEffects(0), |list| list.push(crate::state::EffectSlot { media: live, amount: 1.0 }));
    refresh(&mut show);
    assert_eq!(print(&show, 0), None, "as when it is the surface's media");
}

/// A tempo effect that sweeps a setting's whole range in four bars.
fn sweep() -> Value {
    Value::Effect(crate::fixtures::AttributeEffect { wave: crate::fixtures::Wave::Ramp, bars: 4.0, size: 1.0, phase: 0.0, adapt: true })
}

/// The fingerprints of surface 0 at two times of the show's clock, half a
/// second apart.
fn prints_half_a_second_apart(show: &mut Show) -> (Option<Fingerprint>, Option<Fingerprint>) {
    show.update(10.0);
    let first = print(show, 0);
    show.update(10.5);
    (first, print(show, 0))
}

#[test]
fn a_setting_moved_by_a_tempo_effect_changes_the_fingerprint_as_time_goes() {
    // « Couleur unie » reads no clock, but its second setting is swept on
    // the tempo: the picture is another one at each tick.
    let mut show = show_playing("Couleur unie");
    show.live.set(Setting::SurfaceParamFx(0, ParamKey::of(1)), sweep());
    let (first, second) = prints_half_a_second_apart(&mut show);
    assert!(first.is_some() && second.is_some(), "still at each instant: {first:?}, {second:?}");
    assert_ne!(first, second, "drawn again when the setting has moved");
    // Without the effect, time alone changes nothing.
    let (first, second) = prints_half_a_second_apart(&mut show_playing("Couleur unie"));
    assert_eq!(first, second);
}

#[test]
fn a_setting_moved_by_a_timeline_changes_the_fingerprint_as_time_goes() {
    let mut show = show_playing("Couleur unie");
    let mut timeline = crate::timeline::Timeline::default();
    let setting = Setting::SurfaceParam(0, ParamKey::of(1));
    timeline.set_key(setting, 0.0, Value::Number(0.0));
    timeline.set_key(setting, 16.0, Value::Number(1.0));
    let state = show.live.clone();
    show.scenes.push(crate::model::Scene { name: "Montée".to_owned(), state, timeline, fade: 0.0, skip_auto: false, cell: None });
    show.update(9.0);
    show.launch_scene(0);
    let (first, second) = prints_half_a_second_apart(&mut show);
    assert!(first.is_some() && second.is_some(), "still at each instant: {first:?}, {second:?}");
    assert_ne!(first, second, "the timeline moved the setting");
}

#[test]
fn a_video_is_drawn_again_for_each_of_its_pictures_only() {
    let show = show_playing_file("clip.mp4");
    let with = |state: Option<ImageState>| surface_fingerprint(&show, 0, SIZE, &Internal::new(), &mut |_| state);
    assert_eq!(with(None), None, "no picture yet: nothing kept");
    let first = with(Some(ImageState { size: (1920, 1080), version: 41 }));
    assert!(first.is_some(), "a paused video, or one slower than the screen, is not drawn twice");
    assert_eq!(with(Some(ImageState { size: (1920, 1080), version: 41 })), first);
    assert_ne!(with(Some(ImageState { size: (1920, 1080), version: 42 })), first, "its next picture");
    assert_ne!(with(Some(ImageState::BLACK)), first, "over, and black");
    // An image with the same numbers is another picture.
    let image = show_playing_file("clip.png");
    let same = surface_fingerprint(&image, 0, SIZE, &Internal::new(), &mut |_| Some(ImageState { size: (1920, 1080), version: 41 }));
    assert_ne!(same, first);
}

#[test]
fn a_clock_free_effect_whose_setting_moves_is_drawn_again() {
    // « Luminosité » reads no clock (« Teinte » does: it would be drawn
    // at every frame whatever its settings). Its gain is swept on the
    // tempo: the surface stays still at each instant, yet changes.
    let mut show = show_playing_file("logo.png");
    let effect = add_effect(&mut show, "Luminosité", 1.0);
    let Source::Shader(source) = &show.library[effect].source else { panic!("a shader") };
    assert!(!source.reads_clock(), "the effect itself is clock-free");
    show.live.set(Setting::MediaParamFx(effect, ParamKey::of(1)), sweep());
    let (first, second) = prints_half_a_second_apart(&mut show);
    assert!(first.is_some() && second.is_some(), "still at each instant: {first:?}, {second:?}");
    assert_ne!(first, second, "drawn again when the effect's setting has moved");
    assert!(!keeps(second, first), "so the picture of the tick before is not kept");
}
