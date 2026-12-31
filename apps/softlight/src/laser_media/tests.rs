use super::*;

const WALL: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// The lines of `drawing` on a wall `aspect` times wider than high, with
/// these settings (by name, in 0..1).
fn drawn(drawing: Drawing, aspect: f32, beat: f64, set: &[(&str, f32)]) -> Vec<Path> {
    let laser = LaserDrawing::new(drawing);
    let mut params = Params::defaults(laser.inputs());
    for (name, value) in set {
        let index = laser.inputs().iter().position(|i| i.name == *name).unwrap();
        params.values[index][0] = *value;
    }
    laser.paths(&params, Moment { beat, time: beat / 2.0 }, Support { aspect, outlines: &[WALL.to_vec()] })
}

fn close(a: XY, b: XY) -> bool {
    (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
}

#[test]
fn a_circle_stays_round_on_a_wide_wall() {
    let (low, high) = bounds(&drawn(Drawing::Circle, 4.0, 0.0, &[("taille", 1.0)]));
    assert!(close(low, [0.375, 0.0]) && close(high, [0.625, 1.0]), "{low:?} {high:?}");
}

#[test]
fn a_text_takes_the_whole_width_it_can() {
    let (low, high) = bounds(&drawn(Drawing::Text("SOFTLIGHT".to_owned()), 4.0, 0.0, &[("taille", 1.0)]));
    let (wide, tall) = (high[0] - low[0], high[1] - low[1]);
    assert!((wide - 1.0).abs() < 1e-3 || (tall - 1.0).abs() < 1e-3, "{wide} × {tall}");
    assert!(wide > 0.5 && low[0] >= -1e-3 && high[1] <= 1.001, "{wide} × {tall}");
}

#[test]
fn it_turns_with_the_tempo_without_losing_its_shape() {
    // One turn per beat: a quarter of a beat is a quarter of a turn.
    let line = drawn(Drawing::Line, 2.0, 0.25, &[("tourne", 1.0), ("taille", 1.0)]);
    let ends = [line[0].vertices[0].at, line[0].vertices[1].at];
    // 2 m wide laid flat, so 2 m high once upright, on a wall 1 m high.
    assert!(close(ends[0], [0.5, -0.5]) && close(ends[1], [0.5, 1.5]), "{ends:?}");
}

#[test]
fn an_outline_follows_the_surface_whatever_the_settings() {
    let paths = drawn(Drawing::Outline, 3.0, 0.5, &[]);
    assert_eq!(paths.len(), 1);
    assert!(paths[0].closed && paths[0].vertices.iter().map(|v| v.at).eq(WALL));
    assert_eq!(paths[0].vertices[0].color, [1.0; 3]);
    let pulsed = drawn(Drawing::Outline, 3.0, 0.5, &[("pulse", 1.0)]);
    assert_eq!(pulsed[0].vertices[0].color, [0.5; 3], "half a beat after the beat, half the light");
}

#[test]
fn it_draws_itself_over_its_beats() {
    // Four beats: whole after 80 % of them.
    let long = |beat: f64, how: f32| drawn(Drawing::Line, 1.0, beat, &[("taille", 1.0), ("apparition", how)]).iter().flat_map(Path::segments).map(|(a, b)| b.at[0] - a.at[0]).sum::<f32>();
    assert!((long(1.6, 0.5) - 0.5).abs() < 1e-3);
    assert!((long(3.6, 0.5) - 1.0).abs() < 1e-3);
    for beat in [0.1, 2.0, 3.9] {
        assert!((long(beat, 1.0) - TRAIL).abs() < 1e-3, "a trail keeps its length at {beat}");
    }
}

#[test]
fn the_colours_run_along_the_lines() {
    let ring = drawn(Drawing::Circle, 1.0, 0.0, &[("couleurs", 1.0)]);
    let colors: Vec<Color> = ring[0].vertices.iter().map(|v| v.color).collect();
    assert!(colors[0][0] > 0.99 && colors[0][1] < 0.01 && colors[0][2] < 0.01, "red first: {:?}", colors[0]);
    assert!(colors.iter().any(|c| c[1] > 0.9 && c[0] < 0.1) && colors.iter().any(|c| c[2] > 0.9 && c[0] < 0.1));
    assert!(colors.iter().all(|c| c.iter().sum::<f32>() > 0.9), "never dark");
}

#[test]
fn every_setting_has_its_place_and_a_default_that_draws() {
    for (name, drawing) in BUILT_IN.into_iter().chain([("Texte", Drawing::Text("OK".to_owned()))]) {
        let inputs = LaserDrawing::new(drawing.clone()).inputs();
        assert!(inputs.len() <= crate::isf::MAX_INPUTS);
        assert!(inputs.iter().enumerate().all(|(i, a)| inputs[..i].iter().all(|b| a.name != b.name)), "{name}");
        let paths = drawn(drawing, 1.5, 0.3, &[]);
        assert!(paths.iter().flat_map(|p| &p.vertices).all(|v| (-0.01..=1.01).contains(&v.at[0]) && (-0.01..=1.01).contains(&v.at[1])), "{name}");
        assert!(!paths.is_empty(), "{name}");
    }
}

/// The order the settings are kept in: a show names them by their place.
#[test]
fn the_settings_never_change_places() {
    let names = |inputs: &[Input]| inputs.iter().map(|i| i.name.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(names(&PLAIN), "couleur couleurs defile apparition duree pulse taille angle tourne horizontal vertical");
    assert_eq!(names(&OUTLINE), "couleur couleurs defile apparition duree pulse");
    assert!(names(&POLYGON).ends_with("vertical cotes") && names(&STAR).ends_with("vertical pointes"));
    assert!(names(&WAVE).ends_with("vertical bosses vitesse hauteur") && names(&TEXT).ends_with("vertical passe") && names(&FILE).ends_with("vertical images"));
}

#[test]
fn a_file_that_is_no_laser_file_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("photo.ild");
    std::fs::write(&path, b"rien a voir").unwrap();
    let media = crate::media::from_file(&path).unwrap();
    assert_eq!(media.category, Category::Laser);
    assert!(media.error().is_some());
    assert!(LaserDrawing::new(Drawing::File(dir.path().join("absent.ild"))).error().is_some_and(|e| e.contains("illisible")));
}

#[test]
fn the_simple_shapes_join_a_library_once() {
    let mut library = Vec::new();
    add_built_ins(&mut library);
    add_built_ins(&mut library);
    assert_eq!(library.len(), BUILT_IN.len());
    assert!(library.iter().all(|m| m.category == Category::Laser && m.error().is_none()));
    assert_eq!(text_name("  \nBonne année à tous les amis"), "Texte « Bonne année à tous les a… »");
}
