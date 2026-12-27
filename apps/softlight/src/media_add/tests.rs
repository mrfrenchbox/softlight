use super::*;
use crate::history::tests::Bench;
use crate::layers::Layers;
use crate::model::Mode;
use crate::state::{Setting, Value};
use egui::{Pos2, Vec2};

/// A folder of loops, as the user keeps them: files at the top, others
/// sorted in folders, and what is not a media.
fn loops() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in ["Boucles/Totem.mp4", "Boucles/couverture.txt", "Boucles/Tunnels/Portail.MOV", "Boucles/Tunnels/._Portail.MOV", "Boucles/Geometrie/Grille.mp4", "Boucles/Geometrie/fins/Trait.PNG", "Boucles/Vide/notes.pdf"] {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    dir
}

fn names(show: &Show) -> Vec<&str> {
    show.library.iter().map(|m| m.name.as_str()).collect()
}

/// A show whose library holds only these files.
fn show(files: &[&str]) -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.library = files.iter().map(|f| media::from_file(Path::new(f)).unwrap()).collect();
    show
}

fn files(paths: &[&str]) -> Gathered {
    Gathered { files: paths.iter().map(PathBuf::from).collect(), ..Gathered::default() }
}

#[test]
fn a_folder_gives_its_media_and_those_of_the_folders_inside() {
    let dir = loops();
    let found = gather(&[dir.path().join("Boucles")], true);
    let mut show = show(&[]);
    let added = add(&mut show, &found);
    assert_eq!(names(&show), ["Trait", "Grille", "Totem", "Portail"], "folder by folder, by name whatever the case");
    assert_eq!(added.text, "Dossier « Boucles », 3 sous-dossiers : 4 médias ajoutés");
    assert_eq!((added.new, added.error), (0..4, false));
}

#[test]
fn files_picked_one_by_one_join_the_library_and_the_others_do_not() {
    let dir = loops();
    let pick = ["Boucles/Totem.mp4", "Boucles/couverture.txt", "Boucles/Geometrie/Grille.mp4"].map(|f| dir.path().join(f));
    let mut show = show(&[]);
    assert_eq!(add(&mut show, &gather(&pick, true)).text, "2 médias ajoutés");
    let mut none = self::show(&[]);
    let line = add(&mut none, &gather(&pick[1..2], true));
    assert_eq!((line.text.as_str(), line.new), ("ni image ni vidéo, rien n'a été ajouté", 0..0));
}

#[test]
fn nothing_joins_the_library_twice() {
    let mut show = show(&["/v/Lave.mov"]);
    let added = add(&mut show, &files(&["/v/Lave.mov", "/v/Onde.mp4", "/v/Onde.mp4"]));
    assert_eq!(names(&show), ["Lave", "Onde"]);
    assert_eq!((added.text.as_str(), added.new), ("1 média ajouté, 2 déjà là", 1..2));
    let again = add(&mut show, &files(&["/v/Lave.mov", "/v/Onde.mp4"]));
    assert_eq!((again.text.as_str(), again.new), ("Tout est déjà là : rien n'a été ajouté", 2..2));
    assert_eq!(show.library.len(), 2);
}

#[test]
fn what_is_too_big_or_cannot_be_read_is_said_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for n in 0..=MAX_ADDED {
        std::fs::write(dir.path().join(format!("{n}.mp4")), "").unwrap();
    }
    let mut show = show(&[]);
    let line = add(&mut show, &gather(&[dir.path().to_path_buf()], true));
    assert!(show.library.is_empty() && line.error, "{line:?}");
    assert!(line.text.starts_with("2001 médias d'un coup, c'est trop (2000 au plus)"), "{}", line.text);
    // Live reads no folder, a file alone goes on joining the library.
    let refused = gather(&[dir.path().to_path_buf()], false);
    assert_eq!(refused.told(0, 0), (FOLDER_LOCKED.to_owned(), true));
    assert_eq!(gather(&[dir.path().join("7.mp4")], false).files.len(), 1);
    let unread = Gathered { folders: vec!["Clé".to_owned()], unread: 1, ..Gathered::default() };
    assert_eq!(unread.told(0, 0), ("Dossier « Clé » : ni image ni vidéo, rien n'a été ajouté · 1 dossier illisible".to_owned(), true));
    let several = Gathered { folders: vec!["A".to_owned(), "B".to_owned()], inside: 1, ..Gathered::default() };
    assert_eq!(several.told(3, 0).0, "2 dossiers, 1 sous-dossier : 3 médias ajoutés");
}

/// Adds files as `DesignApp::media_gathered` does.
fn add_to(bench: &mut Bench, paths: &[&str]) -> Added {
    let added = bench.history.one_step(&mut bench.show, &mut bench.patch, &[], |show| add(show, &files(paths)));
    bench.show.media_added = Some(added.clone());
    added
}

/// Whether the line is over, as `DesignApp::follow_added` asks.
fn over(bench: &Bench) -> bool {
    bench.show.added_is_over(bench.history.next_undo_adds().as_ref())
}

#[test]
fn an_addition_is_one_step_taken_back_whole() {
    let mut bench = Bench::demo();
    let before = bench.saved();
    let added = add_to(&mut bench, &["/v/Lave.mov", "/v/Onde.mp4"]);
    let after = bench.saved();
    assert_eq!(bench.history.next_undo(), Some("Ajouter des médias"));
    assert!(!over(&bench) && bench.show.just_added(added.new.start));
    let answer = bench.undo();
    assert_eq!(bench.saved(), before, "the show as it was");
    let line = taken_back(&bench.show, &added.new, &answer);
    assert_eq!((line.text.as_str(), line.error), ("Ajout annulé : 2 médias enlevés", false));
    assert_eq!(bench.history.next_undo(), None, "nothing else was undone");
    bench.redo();
    assert_eq!(bench.saved(), after);
}

#[test]
fn what_was_pending_is_a_step_of_its_own() {
    let mut bench = Bench::demo();
    bench.show.notes.push_str("intro");
    add_to(&mut bench, &["/v/Lave.mov"]);
    assert_eq!(bench.history.next_undo(), Some("Ajouter un média"));
    bench.undo();
    assert_eq!(bench.history.next_undo(), Some("Notes"));
}

#[test]
fn the_line_goes_once_it_could_undo_something_else() {
    let mut bench = Bench::demo();
    let added = add_to(&mut bench, &["/v/Lave.mov"]);
    bench.show.live.set(Setting::SurfaceMedia(0), Value::Media(Some(added.new.start)));
    assert!(!over(&bench), "not a step yet");
    bench.look();
    assert!(over(&bench), "the new media plays: the next undo is that");
    bench.undo();
    assert!(!over(&bench));
    bench.undo();
    assert!(over(&bench), "undone with Ctrl+Z");
    // A line with nothing to take back goes by itself.
    bench.show.media_added = Some(Added::said("Tout est déjà là".to_owned(), false, bench.show.now));
    assert!(!over(&bench));
    bench.show.now += LINE_STAYS;
    assert!(over(&bench));
}

#[test]
fn media_that_cannot_go_say_why() {
    let mut bench = Bench::demo();
    let added = add_to(&mut bench, &["/v/Lave.mov", "/v/Onde.mp4"]);
    // A HAP copy joins the library after them.
    bench.show.library.push(media::from_file(Path::new("/v/Lave.hap.mov")).unwrap());
    bench.history.library_read(&bench.show);
    let answer = bench.undo();
    let line = taken_back(&bench.show, &added.new, &answer);
    assert_eq!((line.text.as_str(), line.error), ("les 2 médias restent dans la bibliothèque : d'autres médias sont arrivés après", true));
}

/// One frame of `draw` in a window of `size`, its events at `time`.
fn frame(ctx: &egui::Context, size: Vec2, time: f64, events: Vec<egui::Event>, draw: impl FnMut(&mut Ui)) -> egui::FullOutput {
    let input = egui::RawInput { time: Some(time), events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
    let mut output = ctx.run_ui(input, draw);
    output.textures_delta.clear();
    output
}

/// Clicks on each of these texts in turn, letting menus open.
fn click_on(ctx: &egui::Context, size: Vec2, texts: &[&str], mut draw: impl FnMut(&mut Ui)) {
    let mut time = 0.0;
    for text in texts {
        let mut shown = Vec::new();
        for _ in 0..3 {
            time += 0.5;
            shown = crate::off_screen::places_in(&frame(ctx, size, time, Vec::new(), &mut draw), text);
        }
        let at = *shown.first().unwrap_or_else(|| panic!("« {text} » not drawn"));
        for events in crate::off_screen::click(at) {
            time += 0.05;
            frame(ctx, size, time, events, &mut draw);
        }
    }
}

#[test]
fn the_button_asks_for_files_or_for_a_folder_but_not_in_live() {
    let size = Vec2::new(500.0, 300.0);
    for (entry, asked) in [("Des fichiers…", Ask::AddFiles), ("Un dossier…", Ask::AddFolder)] {
        let ctx = egui::Context::default();
        let show = show(&[]);
        click_on(&ctx, size, &["Ajouter", entry], |ui| button(ui, &show));
        assert_eq!(deferred::take_asked(&ctx), [asked]);
    }
    let ctx = egui::Context::default();
    let mut live = show(&[]);
    live.mode = Mode::Live;
    click_on(&ctx, size, &["Ajouter"], |ui| button(ui, &live));
    let output = frame(&ctx, size, 9.0, Vec::new(), |ui| button(ui, &live));
    assert!(crate::off_screen::places_in(&output, "Des fichiers…").is_empty(), "the menu does not open");
}

#[test]
fn the_line_offers_to_take_back_only_what_was_added() {
    let size = Vec2::new(500.0, 300.0);
    let ctx = egui::Context::default();
    let mut show = show(&["/v/Lave.mov"]);
    let added = add(&mut show, &files(&["/v/Onde.mp4"]));
    show.media_added = Some(added);
    click_on(&ctx, size, &["Annuler l'ajout"], |ui| told_line(ui, &mut show));
    assert!(show.media_added.as_ref().is_some_and(|a| a.take_back));
    let nothing = add(&mut show, &files(&["/v/Onde.mp4"]));
    show.media_added = Some(nothing);
    let output = frame(&ctx, size, 9.0, Vec::new(), |ui| told_line(ui, &mut show));
    assert!(crate::off_screen::places_in(&output, "Annuler l'ajout").is_empty());
    assert_eq!(crate::off_screen::places_in(&output, "Tout est déjà là").len(), 1);
}

#[test]
fn the_open_grid_shows_the_new_ones_even_far_down() {
    let ctx = egui::Context::default();
    let size = Vec2::new(1200.0, 700.0);
    let mut show = show(&[]);
    show.add_surface(crate::surfaces::Surface::new("Mur gauche", crate::surfaces::Shape::Quad([Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)])));
    let many: Vec<String> = (0..200).map(|n| format!("/v/Boucle {n:03}.mp4")).collect();
    add(&mut show, &files(&many.iter().map(String::as_str).collect::<Vec<_>>()));
    show.choose_media(&[0]);
    let layers = Layers::default();
    let grid = |ui: &mut Ui, show: &mut Show| crate::media_grid::media_grid(ui.ctx(), show, &layers);
    for n in 0..3 {
        frame(&ctx, size, f64::from(n), Vec::new(), |ui| grid(ui, &mut show));
    }
    let added = add(&mut show, &files(&["/v/Neuve.mp4"]));
    show.media_added = Some(added);
    let mut output = egui::FullOutput::default();
    for n in 3..6 {
        output = frame(&ctx, size, f64::from(n), Vec::new(), |ui| grid(ui, &mut show));
    }
    assert_eq!(crate::off_screen::places_in(&output, "Neuve").len(), 1, "scrolled to it");
    assert_eq!(crate::off_screen::places_in(&output, "Nouveau").len(), 1, "and marked");
    assert_eq!(crate::off_screen::places_in(&output, "1 média ajouté").len(), 1);
}

/// `SOFTLIGHT_IMAGES=<folder> cargo test -p softlight images_of`.
#[test]
fn images_of_the_added_media() {
    let mut show = show(&["/v/Tribal/Totem.mp4", "/v/Tribal/Lave.mov", "/v/neon/Onde.mp4", "/images/Logo.png"]);
    show.add_surface(crate::surfaces::Surface::new("Mur gauche", crate::surfaces::Shape::Quad([Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)])));
    show.tab = Tab::Media;
    let found = Gathered { folders: vec!["Boucles".to_owned()], inside: 2, ..files(&["/v/Boucles/Tunnels/Portail.mp4", "/v/Boucles/Tunnels/Hélice.mp4", "/v/Boucles/Geometrie/Grille.mp4", "/v/Tribal/Totem.mp4"]) };
    let line = add(&mut show, &found);
    show.media_added = Some(line);
    let layers = Layers::default();
    let size = Vec2::new(1180.0, 640.0);
    show.choose_media(&[0]);
    let grid = |ui: &mut Ui, show: &mut Show| crate::media_grid::media_grid(ui.ctx(), show, &layers);
    crate::off_screen::picture("ajouter-grille", size, &[], |ui| grid(ui, &mut show));
    let at = crate::off_screen::place_of(size, "Ajouter", |ui| grid(ui, &mut show)).unwrap();
    crate::off_screen::picture("ajouter-menu", size, &crate::off_screen::click(at), |ui| grid(ui, &mut show));
    show.media_grid = None;
    let mut state = crate::sidebar::SidebarState::default();
    crate::off_screen::picture("ajouter-onglet", Vec2::new(300.0, 640.0), &[], |ui| crate::sidebar::side_bar(ui, &mut show, &mut state, &layers));
}
