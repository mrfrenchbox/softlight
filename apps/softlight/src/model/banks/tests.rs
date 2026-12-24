use std::path::Path;

use super::*;
use crate::timeline::Timeline;

fn empty() -> Show {
    Show::empty(Path::new("pas-de-materiaux"))
}

fn cue(name: &str, at: Option<(usize, usize, usize)>) -> Cue {
    let cell = at.map(|(bank, column, row)| Cell { bank, column, row, color: None });
    Cue { name: name.to_owned(), state: State::default(), timeline: Timeline::default(), trigger: TriggerMode::Toggle, cell }
}

fn with_cues(cells: &[Option<(usize, usize, usize)>]) -> Show {
    let mut show = empty();
    show.banks = vec!["A".to_owned(), "B".to_owned()];
    show.cues = cells.iter().map(|at| cue("Cue", *at)).collect();
    show
}

fn running(show: &Show) -> Vec<usize> {
    show.active_cues.iter().map(|(i, _)| *i).collect()
}

/// (column, row) of each cue.
fn places(show: &Show) -> Vec<(usize, usize)> {
    show.cues.iter().filter_map(|c| c.cell).map(|c| (c.column, c.row)).collect()
}

/// `scenes` in bank 0 and as many in bank 1, none playing.
fn two_banks(scenes: usize) -> Show {
    let mut show = empty();
    for _ in 0..scenes {
        show.store_scene();
    }
    show.add_bank();
    for _ in 0..scenes {
        show.store_scene();
    }
    show.current_scene = None;
    show.bank_view.bank = 0;
    show
}

#[test]
fn a_cue_takes_the_place_of_the_one_playing_in_its_column() {
    let mut show = with_cues(&[Some((0, 0, 0)), Some((0, 0, 1)), Some((0, 1, 0)), Some((1, 0, 0))]);
    for index in [0, 2, 3] {
        show.toggle_cue(index);
    }
    assert_eq!(running(&show), vec![0, 2, 3], "other columns and other banks play together");
    show.toggle_cue(1);
    assert_eq!(running(&show), vec![2, 3, 1]);
    show.toggle_cue(1);
    assert_eq!(running(&show), vec![2, 3], "the replaced one does not come back");
}

#[test]
fn a_held_cue_replaces_too_and_its_release_stops_only_itself() {
    let mut show = with_cues(&[Some((0, 0, 0)), Some((0, 0, 1))]);
    show.cues[0].trigger = TriggerMode::Held;
    show.start_cue(0);
    show.start_cue(1);
    assert_eq!(running(&show), vec![1]);
    show.stop_cue(0);
    assert_eq!(running(&show), vec![1]);
}

#[test]
fn cues_with_no_place_play_together() {
    let mut show = with_cues(&[None, None]);
    show.toggle_cue(0);
    show.toggle_cue(1);
    assert_eq!(running(&show), vec![0, 1]);
}

#[test]
fn cues_from_before_the_banks_each_get_a_column_even_past_the_tenth() {
    let mut show = with_cues(&[None; 14]);
    show.settle_cells();
    assert_eq!(places(&show), (0..14).map(|c| (c, 0)).collect::<Vec<_>>());
    for index in 0..14 {
        show.toggle_cue(index);
    }
    assert_eq!(running(&show).len(), 14, "they all play together, as before");
}

#[test]
fn impossible_places_are_given_again_and_the_others_stay() {
    let mut show = with_cues(&[Some((0, 4, 2)), Some((0, 4, 2)), Some((7, 0, 0)), Some((0, usize::MAX, 0)), Some((1, 3, 3))]);
    show.settle_cells();
    assert_eq!(places(&show), vec![(4, 2), (5, 0), (6, 0), (7, 0), (3, 3)]);
    let settled = show.cues.clone();
    show.settle_cells();
    assert_eq!(show.cues, settled, "nothing moves the second time");
}

#[test]
fn new_cues_fill_the_first_free_cell_line_by_line() {
    let mut show = empty();
    for _ in 0..12 {
        show.new_cue_from_selection();
    }
    assert_eq!(places(&show)[9..], [(9, 0), (0, 1), (1, 1)]);
    show.delete_cue(3);
    show.new_cue_from_selection();
    assert_eq!(places(&show).last(), Some(&(3, 0)));
}

#[test]
fn a_cell_moves_and_changes_place_with_the_one_there() {
    let mut show = with_cues(&[Some((0, 0, 0)), Some((0, 1, 0)), Some((1, 1, 0))]);
    show.toggle_cue(0);
    show.move_cell(Clip::Cue(0), 5, 7);
    assert_eq!(places(&show), vec![(5, 7), (1, 0), (1, 0)], "gaps are allowed");
    show.move_cell(Clip::Cue(0), 1, 0);
    assert_eq!(places(&show), vec![(1, 0), (5, 7), (1, 0)]);
    assert_eq!(running(&show), vec![0], "moving starts and stops nothing");
}

#[test]
fn go_and_previous_stay_in_the_bank_of_the_scene_that_plays() {
    let mut show = two_banks(3);
    show.launch_scene(3);
    let mut order = Vec::new();
    for _ in 0..3 {
        show.go();
        order.push(show.current_scene);
    }
    assert_eq!(order, vec![Some(4), Some(5), Some(3)], "whatever bank is looked at");
    show.previous_scene();
    assert_eq!(show.current_scene, Some(5));
}

#[test]
fn with_nothing_playing_go_starts_the_bank_looked_at() {
    let mut show = two_banks(2);
    show.bank_view.bank = 1;
    show.go();
    assert_eq!(show.current_scene, Some(2));
    show.current_scene = None;
    show.add_bank();
    show.go();
    assert_eq!(show.current_scene, Some(0), "an empty bank: the first that has scenes");
    empty().go();
}

#[test]
fn go_follows_the_order_the_scenes_were_put_in() {
    let mut show = two_banks(3);
    show.launch_scene(0);
    show.move_cell(Clip::Scene(2), 4, 0);
    assert_eq!(show.bank_scenes(0), vec![0, 2, 1], "line by line, from left to right");
    show.go();
    assert_eq!(show.current_scene, Some(2));
}

#[test]
fn looking_at_another_bank_starts_and_stops_nothing() {
    let mut show = two_banks(1);
    show.launch_scene(0);
    show.new_cue_from_selection();
    show.toggle_cue(0);
    show.bank_view.bank = 1;
    show.update(1.0);
    assert_eq!((show.current_scene, running(&show)), (Some(0), vec![0]));
}

#[test]
fn only_an_empty_bank_is_deleted_and_the_next_ones_follow() {
    let mut show = two_banks(1);
    show.delete_bank(0);
    assert_eq!(show.banks.len(), 2, "it holds a scene");
    show.move_to_bank(Clip::Scene(0), 1);
    assert_eq!(show.bank_scenes(1), vec![1, 0]);
    show.delete_bank(0);
    assert_eq!(show.banks, vec!["Banque 2".to_owned()]);
    assert_eq!(show.bank_scenes(0), vec![1, 0]);
    show.scenes.clear();
    show.delete_bank(0);
    assert_eq!(show.banks.len(), 1, "one bank is always there");
}

#[test]
fn moving_to_another_bank_keeps_the_colour() {
    let mut show = with_cues(&[Some((0, 2, 2)), Some((1, 0, 0))]);
    if let Some(cell) = show.cell_mut(Clip::Cue(0)) {
        cell.color = Some(3);
    }
    show.move_to_bank(Clip::Cue(0), 1);
    assert_eq!(show.cell(Clip::Cue(0)), Some(Cell { bank: 1, column: 1, row: 0, color: Some(3) }));
}

#[test]
fn the_banks_are_saved_and_a_show_from_before_opens_in_one() {
    let mut show = two_banks(2);
    show.new_cue_from_selection();
    show.new_cue_from_selection();
    show.move_cell(Clip::Cue(1), 0, 3);
    show.banks[1] = "Final".to_owned();
    let text = crate::document::to_text(&show, &[]).unwrap();
    let (back, warnings) = crate::document::from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((&back.banks, &back.scenes, &back.cues), (&show.banks, &show.scenes, &show.cues));

    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    old.as_object_mut().unwrap().remove("banks");
    for list in ["scenes", "cues"] {
        for clip in old[list].as_array_mut().unwrap() {
            clip.as_object_mut().unwrap().remove("cell");
        }
    }
    let (opened, _) = crate::document::from_text(&old.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(opened.banks.len(), 1);
    assert_eq!(opened.bank_scenes(0), vec![0, 1, 2, 3], "in the show's order");
    assert_eq!(places(&opened), vec![(1, 0), (2, 0)], "each in its column, after the scenes'");
    assert!(opened.scenes.iter().all(|s| s.cell.is_some_and(|c| c.column == 0)));
}

#[test]
fn scenes_and_cues_share_the_cells_and_change_places() {
    let mut show = two_banks(1);
    show.new_cue_from_selection();
    assert_eq!(places(&show), vec![(1, 0)], "the scene has the first cell");
    show.launch_scene(0);
    show.toggle_cue(0);
    show.move_cell(Clip::Cue(0), 0, 0);
    assert_eq!(show.bank_clips(0).into_iter().collect::<Vec<_>>(), vec![((0, 0), Clip::Cue(0)), ((1, 0), Clip::Scene(0))]);
    show.move_cell(Clip::Scene(0), 0, 1);
    show.launch_scene(0);
    assert_eq!((show.current_scene, running(&show)), (Some(0), vec![0]), "in one column, a scene and a cue play together");
}

#[test]
fn a_new_scene_goes_under_the_last_one_and_go_plays_it_last() {
    let mut show = two_banks(2);
    show.move_cell(Clip::Scene(1), 3, 1);
    show.cues.push(cue("Dessous", Some((0, 3, 2))));
    show.store_scene();
    assert_eq!(show.cell(Clip::Scene(4)).map(|c| (c.column, c.row)), Some((3, 3)));
    assert_eq!(show.bank_scenes(0), vec![0, 1, 4]);
}

#[test]
fn a_scene_and_a_cue_saved_in_the_same_cell_are_put_apart() {
    let mut show = two_banks(1);
    show.cues.push(cue("Cue", Some((0, 0, 0))));
    show.settle_cells();
    assert_eq!((show.cell(Clip::Scene(0)).map(|c| c.column), places(&show)), (Some(0), vec![(1, 0)]));
}
