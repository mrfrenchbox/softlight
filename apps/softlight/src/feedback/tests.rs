//! Tests of the « Donner mon avis » window: what is copied, what the
//! form's address holds, and what the buttons do.

use super::*;

fn view(kind: Kind, text: &str) -> FeedbackView {
    FeedbackView { kind, text: text.to_owned(), ..FeedbackView::default() }
}

#[test]
fn an_address_is_encoded_byte_by_byte() {
    assert_eq!(encoded("Été & co #1\n+"), "%C3%89t%C3%A9%20%26%20co%20%231%0A%2B");
    assert_eq!(encoded("a-b_c.d~9"), "a-b_c.d~9");
}

#[test]
fn an_idea_fills_its_form() {
    let (address, whole) = view(Kind::Idea, "  Un mode nuit\net plus  ").address();
    assert!(whole);
    assert_eq!(address, format!("{NEW_ISSUE}?template=1-idee.yml&title=Id%C3%A9e%20%3A%20Un%20mode%20nuit&idee=Un%20mode%20nuit%0Aet%20plus"));
}

#[test]
fn the_names_in_the_address_are_the_forms_fields() {
    let forms = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/ISSUE_TEMPLATE");
    for kind in Kind::ALL {
        let mut view = view(kind, "texte");
        view.gear = "PAR".to_owned();
        view.details = Some("Carte graphique : X".to_owned());
        let form = std::fs::read_to_string(forms.join(kind.form().0)).unwrap();
        let (address, _) = view.address();
        for pair in address.split_once('?').unwrap().1.split('&') {
            let name = pair.split_once('=').unwrap().0;
            assert!(matches!(name, "template" | "title") || form.contains(&format!("id: {name}\n")), "{kind:?}: {name}");
        }
    }
    let problem = std::fs::read_to_string(forms.join(Kind::Problem.form().0)).unwrap();
    assert!(problem.contains(&format!("- {}\n", system())), "the system is one of the form's choices");
}

#[test]
fn a_text_too_long_opens_the_form_empty_and_says_so() {
    let ctx = egui::Context::default();
    let mut view = view(Kind::Idea, &"é".repeat(MAX_ADDRESS));
    let (address, whole) = view.address();
    assert!(!whole && address.len() < MAX_ADDRESS);
    assert_eq!(address, format!("{NEW_ISSUE}?template=1-idee.yml"));
    serve(&ctx, &mut view, Asked::GitHub);
    assert!(view.done.is_some_and(|said| said.contains("trop long")));
}

#[test]
fn details_keep_the_last_errors_and_hide_the_users_folder() {
    let errors = (0..40).map(|i| format!("/home/marie/show {i} : illisible")).collect::<Vec<_>>().join("\n");
    let text = details(Some("RTX"), &errors, Some("/home/marie"));
    assert!(text.starts_with("Carte graphique : RTX\n"));
    assert!(text.contains("~/show 39") && text.contains("~/show 28") && !text.contains("show 27"));
    assert!(!text.contains("marie"));
    let windows = details(None, r#"C:\Users\marie\a.mp4, "C:\\Users\\marie\\b.mp4""#, Some(r"C:\Users\marie"));
    assert!(!windows.contains("marie"), "{windows}");
    assert_eq!(details(None, "\n", Some("/home/marie")), "", "nothing to join");
}

#[test]
fn details_go_only_with_a_problem_and_only_when_ticked() {
    let mut view = view(Kind::Problem, "Noir");
    view.details = Some("Carte graphique : X".to_owned());
    assert!(view.message().contains("Carte graphique : X") && view.address().0.contains("&erreurs="));
    view.leave_out = true;
    assert!(!view.message().contains("Carte graphique") && !view.address().0.contains("&erreurs="));
    view.leave_out = false;
    view.kind = Kind::Idea;
    assert!(!view.message().contains("Carte graphique"));
}

#[test]
fn nothing_written_is_nothing_to_send() {
    assert!(!view(Kind::Idea, " \n ").ready());
    let mut gear = view(Kind::Gear, "");
    assert!(!gear.ready());
    gear.gear = "PAR SHEHDS".to_owned();
    assert!(gear.ready() && gear.message().contains("Matériel : PAR SHEHDS"));
    gear.kind = Kind::Idea;
    assert!(!gear.ready(), "the gear is not part of an idea");
}

#[test]
fn copying_sends_nothing_and_github_opens_the_form() {
    let ctx = egui::Context::default();
    let mut view = view(Kind::Idea, "Un mode nuit");
    for (asked, opens) in [(Asked::Copy, false), (Asked::GitHub, true)] {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| serve(ui.ctx(), &mut view, asked));
        output.textures_delta.clear();
        let commands = &output.platform_output.commands;
        assert!(commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t.contains("Un mode nuit"))));
        assert_eq!(commands.iter().any(|c| matches!(c, egui::OutputCommand::OpenUrl(_))), opens);
    }
}

#[test]
fn the_window_draws_every_kind_and_shows_what_is_joined() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    for kind in Kind::ALL {
        let mut view = view(kind, "Bonjour");
        view.details = Some("Carte graphique : X".to_owned());
        let mut asked = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| asked = window_body(ui, &mut view, false));
        output.textures_delta.clear();
        assert_eq!(asked, None, "nothing is clicked");
        assert!(drawn(&output, "Joint : softlight"));
        assert_eq!(drawn(&output, "Carte graphique : X"), kind == Kind::Problem, "{kind:?}");
    }
}

/// Whether `text` is drawn in `output`.
fn drawn(output: &egui::FullOutput, text: &str) -> bool {
    output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(text)))
}

/// Pictures to look at (`off_screen.rs`): an idea in Live, a problem, a
/// gear trial just copied.
#[test]
fn images_of_the_window() {
    let mut idea = view(Kind::Idea, "");
    crate::off_screen::picture("avis-idee", egui::vec2(480.0, 260.0), &[], |ui| {
        let _ = window_body(ui, &mut idea, false);
    });
    let mut problem = view(Kind::Problem, "La sortie 2 devient noire quand je lance la scène « Drop ».");
    problem.details = Some(details(Some("NVIDIA GeForce RTX 3090 (dédiée, Vulkan)"), "--- softlight 0.1.0 (linux x86_64) ---\n/home/x/boucle.mp4 : illisible", Some("/home/x")));
    crate::off_screen::picture("avis-probleme", egui::vec2(480.0, 360.0), &[], |ui| {
        let _ = window_body(ui, &mut problem, true);
    });
    let mut gear = view(Kind::Gear, "Les couleurs marchent, le strobe non.");
    gear.gear = "PAR LED 7x18 W".to_owned();
    gear.done = Some("Copié : colle-le dans un message.");
    crate::off_screen::picture("avis-essai", egui::vec2(480.0, 290.0), &[], |ui| {
        let _ = window_body(ui, &mut gear, true);
    });
}
