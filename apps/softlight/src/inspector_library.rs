//! Making your own materials and effects: a new ISF file from a template,
//! the folder they live in, and opening one in a text editor. softlight
//! reloads a saved file within about a second (the folder is looked at
//! every second, between two frames: `between_frames.rs`).
//!
//! `library_tools` is drawn under the Médias tab (`sidebar::library`) and
//! `user_file_actions` in a media's inspector (`inspector::media_panel`),
//! every frame they are shown, on the window's thread. The editor and the
//! file browser are started without waiting for them; a failure goes to
//! the status bar (`files::notify`).

use std::path::Path;
use std::process::Command;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::media::Media;
use crate::model::Show;
use crate::theme;

/// Buttons under the library: new material, materials folder.
pub fn library_tools(ui: &mut Ui, show: &mut Show) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(format!("{}  Nouveau matériau", icon::PLUS))
            .on_hover_text("Crée un fichier ISF modèle dans ton dossier de matériaux et l'ouvre dans l'éditeur de texte")
            .clicked()
        {
            match show.new_user_material() {
                Ok(path) => open_in_editor(ui.ctx(), &path),
                Err(e) => crate::files::notify(ui.ctx(), format!("nouveau matériau impossible : {e}"), true),
            }
        }
        if ui
            .button(format!("{}  Dossier", icon::FOLDER_OPEN))
            .on_hover_text("Ouvre le dossier de tes matériaux : dépose-y des fichiers .fs (ISF, comme ceux de MadMapper)")
            .clicked()
        {
            if let Err(e) = std::fs::create_dir_all(&show.materials_dir) {
                crate::files::notify(ui.ctx(), format!("dossier des matériaux impossible à créer : {e}"), true);
            }
            open_folder(ui.ctx(), &show.materials_dir);
        }
        crate::laser_media_ui::new_text_button(ui, show);
    });
    ui.label(
        RichText::new("Tes matériaux et effets sont des fichiers .fs au format ISF (comme MadMapper). Enregistre le fichier : softlight le recharge tout seul.")
            .small()
            .color(theme::TEXT_FAINT),
    );
}

/// For a user's own shader: open it, show where it is.
pub fn user_file_actions(ui: &mut Ui, media: &Media) {
    let Some(path) = media.user_file() else { return };
    ui.horizontal_wrapped(|ui| {
        if ui.button(format!("{}  Modifier le code", icon::CODE)).on_hover_text(path.display().to_string()).clicked() {
            open_in_editor(ui.ctx(), path);
        }
        if ui.button(format!("{}  Dossier", icon::FOLDER_OPEN)).clicked()
            && let Some(dir) = path.parent()
        {
            open_folder(ui.ctx(), dir);
        }
    });
}

/// Opens a text file in the system's plain text editor (Notepad,
/// TextEdit, or what `xdg-open` picks). A failure goes to the status bar.
pub fn open_in_editor(ctx: &egui::Context, path: &Path) {
    let result = if cfg!(target_os = "windows") {
        Command::new("notepad").arg(path).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg("-t").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    if let Err(e) = result {
        crate::files::notify(ctx, format!("impossible d'ouvrir {} : {e}", path.display()), true);
    }
}

/// Shows a folder in the system's file browser. A failure goes to the
/// status bar.
pub fn open_folder(ctx: &egui::Context, path: &Path) {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = Command::new(program).arg(path).spawn() {
        crate::files::notify(ctx, format!("impossible d'ouvrir {} : {e}", path.display()), true);
    }
}
