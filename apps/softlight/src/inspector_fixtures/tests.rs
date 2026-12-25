//! Tests of the fixtures' inspector as it is drawn, on made-up frames.

use super::*;
use crate::fixtures::Attribute;
use crate::state::Value;
use crate::motion::testing::{hero_show, sine};

#[test]
fn opening_the_manual_values_of_moving_heads_that_play_a_movement_changes_nothing() {
    // Seen at a party: the heads went to their end stops when this section
    // was opened on fixtures whose pan or tilt followed the tempo.
    for read_in_dialog in [false, true] {
        let (mut show, _patch) = hero_show(read_in_dialog);
        let heads: Vec<usize> = (0..show.elements.len()).collect();
        show.selection = heads.iter().copied().collect();
        for &head in &heads {
            for (attribute, value) in [(Attribute::Pan, 0.42), (Attribute::Tilt, 0.31)] {
                show.live.set(attr_setting(head, attribute), Value::Number(value));
                show.live.set(Setting::AttrFx(head, attribute), Value::Effect(sine(8.0)));
            }
        }
        show.update(1.0);
        let before = format!("{:?}", show.live);
        let rows = rules::rows(&show, &heads);
        assert!(rows.iter().any(|r| r.attribute == Attribute::Pan));
        let ctx = egui::Context::default();
        for _ in 0..4 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 4000.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                for row in &rows {
                    attr_row(ui, &mut show, heads.len(), row);
                }
            });
            output.textures_delta.clear();
        }
        assert_eq!(format!("{:?}", show.live), before);
    }
}
