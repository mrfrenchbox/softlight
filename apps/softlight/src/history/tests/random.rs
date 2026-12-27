//! Many random edits, then everything undone back to the exact starting
//! show, then redone; the same with scenes launched and controllers moved
//! in between (what plays never moves); and what the history costs on a
//! large show.

use std::time::Instant;

use super::*;

/// A small random number generator (xorshift), so a failure can be
/// replayed from its seed.
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(below.max(1)).unwrap()).unwrap()
    }

    pub fn unit(&mut self) -> f32 {
        f32::from(u16::try_from(self.roll(1001)).unwrap()) / 1000.0
    }
}

/// One random edit of the user's, always possible on the show as it is.
fn edit(show: &mut Show, patch: &mut sl_show::Show, dice: &mut Dice, next_id: &mut u32) {
    let surfaces = show.surfaces.len();
    match dice.roll(16) {
        0 if surfaces > 0 => show.surfaces[dice.roll(surfaces)].shape.set_handle(0, Pos2::new(dice.unit() * 20.0, dice.unit() * 12.0)),
        1 if surfaces > 1 => crate::surfaces::move_layer(show, dice.roll(surfaces - 1), 1),
        2 if surfaces > 2 => show.delete_surface(dice.roll(surfaces)),
        3 => crate::surfaces::add_surface(show, "triangle"),
        4 if surfaces > 0 => show.duplicate_surface(dice.roll(surfaces)),
        5 => show.set_by_hand(Setting::FixtureIntensity(dice.roll(show.elements.len())), Value::Number(dice.unit())),
        6 if surfaces > 0 => show.set_by_hand(Setting::SurfaceOpacity(dice.roll(surfaces)), Value::Number(dice.unit())),
        7 => show.store_scene(),
        8 if show.scenes.len() > 1 => show.delete_scene(dice.roll(show.scenes.len())),
        9 if !show.scenes.is_empty() => {
            let scene = dice.roll(show.scenes.len());
            show.scenes[scene].timeline.set_key(Setting::SurfaceOpacity(0), dice.unit() * 4.0, Value::Number(dice.unit()));
        }
        10 => {
            show.focus = Focus::Fixtures;
            show.selection = [dice.roll(show.elements.len())].into_iter().collect();
            show.new_cue_from_selection();
        }
        11 => show.notes.push('·'),
        12 => {
            let element = dice.roll(show.elements.len());
            show.elements[element].pos += Vec2::new(dice.unit(), dice.unit());
        }
        13 => {
            add(show, patch, bars(*next_id, 2), Kind::LedBar, &GroupChoice::New("Ajout".to_owned())).unwrap();
            *next_id += 2;
        }
        14 if !show.outputs.is_empty() => {
            let output = dice.roll(show.outputs.len());
            show.outputs[output].settings.edges.top.width = dice.unit() * 0.3;
        }
        _ => show.duplicate_media(dice.roll(show.library.len())),
    }
}

/// The canvas text without what plays and without the live state (which
/// a scene launch rewrites), and the patch.
fn shape_of(bench: &mut Bench) -> (String, sl_show::ShowData) {
    let (text, patch) = bench.saved();
    let mut canvas: serde_json::Value = serde_json::from_str(&text).unwrap();
    for playing in ["live", "master", "bpm"] {
        canvas.as_object_mut().unwrap().remove(playing);
    }
    (canvas.to_string(), patch)
}

/// `count` random edits, each a step; returns how many steps were made.
fn edits(bench: &mut Bench, dice: &mut Dice, count: usize, next_id: &mut u32) -> usize {
    let mut steps = 0;
    for _ in 0..count {
        edit(&mut bench.show, &mut bench.patch, dice, next_id);
        if bench.look() {
            steps += 1;
        }
    }
    steps
}

#[test]
fn many_random_edits_undone_back_to_the_exact_start_then_redone() {
    for seed in [7, 1234, 98_765] {
        let mut bench = Bench::demo();
        let mut dice = Dice(seed);
        let mut next_id = 100;
        let start = bench.saved();
        let steps = edits(&mut bench, &mut dice, 80, &mut next_id);
        let end = bench.saved();
        for n in 0..steps {
            assert!(done(&bench.undo()), "seed {seed}: undo {n} of {steps}");
        }
        assert_eq!(bench.undo(), Answer::Nothing);
        assert_eq!(bench.saved(), start, "seed {seed}: back to the exact start");
        for n in 0..steps {
            assert!(done(&bench.redo()), "seed {seed}: redo {n} of {steps}");
        }
        assert_eq!(bench.saved(), end, "seed {seed}: forward to the exact end");
    }
}

#[test]
fn random_edits_with_playing_in_between_never_move_what_plays() {
    for seed in [3, 4242] {
        let mut bench = Bench::demo();
        let mut dice = Dice(seed);
        let mut next_id = 100;
        let start = shape_of(&mut bench);
        let mut steps = 0;
        let mut now = 0.0;
        for round in 0..30 {
            steps += edits(&mut bench, &mut dice, 3, &mut next_id);
            now += 0.1;
            let show = &mut bench.show;
            match round % 3 {
                0 if !show.scenes.is_empty() => show.launch_scene(dice.roll(show.scenes.len())),
                1 => show.set_from_controller(Setting::FixtureIntensity(dice.roll(show.elements.len())), Value::Number(dice.unit())),
                _ => show.master = dice.unit(),
            }
            show.update(now);
        }
        // Undo everything that can be: what plays stays as it is (the
        // running scene may come back after an « Enregistrer » undone).
        let without_scene = |show: &Show| {
            let (_, cues, master, blackout, bpm, fading) = playing(show);
            (cues, master, blackout, bpm, fading)
        };
        let mut undone = 0;
        loop {
            let before = without_scene(&bench.show);
            match bench.undo() {
                Answer::Done { .. } => undone += 1,
                Answer::Nothing => break,
                Answer::Refused(why) => {
                    // A running cue or an animated scene would go: stopped,
                    // like the user would, then undone.
                    assert!(why.contains("joue"), "seed {seed}: {why}");
                    bench.show.active_cues.clear();
                    bench.show.launch_scene(0);
                    bench.look();
                    continue;
                }
            }
            assert_eq!(without_scene(&bench.show), before, "seed {seed}: undo {undone}");
        }
        assert!(undone <= steps, "seed {seed}");
        assert_eq!(shape_of(&mut bench), start, "seed {seed}: the show is back, whatever played");
    }
}

#[test]
fn what_the_history_costs_on_a_large_show() {
    // The demonstration show and 400 patched fixtures.
    let started = Instant::now();
    let mut bench = Bench::with_bars(400);
    let made = started.elapsed();
    let time = |bench: &mut Bench, f: &dyn Fn(&mut Bench)| {
        let at = Instant::now();
        f(bench);
        at.elapsed()
    };
    let idle = time(&mut bench, &|b| assert!(!b.look()));
    let slider = time(&mut bench, &|b| {
        b.show.set_by_hand(Setting::FixtureIntensity(300), Value::Number(0.5));
        assert!(b.look());
    });
    let moved = time(&mut bench, &|b| {
        for e in &mut b.show.elements {
            e.pos.x += 0.1;
        }
        assert!(b.look());
    });
    let undo = time(&mut bench, &|b| assert!(done(&b.undo())));
    let bytes = bench.history.steps.bytes();
    println!("history of the demo + 400 fixtures: made in {made:?}, a look with nothing changed {idle:?}, a slider step {slider:?}, a step moving every fixture {moved:?}, an undo {undo:?}, {bytes} bytes kept");
    // Generous bounds: a debug build on a slow machine stays far under them.
    assert!(idle.as_millis() < 250 && slider.as_millis() < 250, "{idle:?} {slider:?}");
    assert!(bytes < 4 * 1024 * 1024, "{bytes}");
}
