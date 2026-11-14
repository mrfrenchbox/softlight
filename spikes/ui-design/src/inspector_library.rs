//! Making your own materials and effects: a new ISF file from a template,
//! the folder they live in, and opening one in a text editor. softlight
//! reloads a file as soon as it is saved.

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
                Ok(path) => open_in_editor(&path),
                Err(e) => eprintln!("nouveau matériau : {e}"),
            }
        }
        if ui
            .button(format!("{}  Dossier", icon::FOLDER_OPEN))
            .on_hover_text("Ouvre le dossier de tes matériaux : dépose-y des fichiers .fs (ISF, comme ceux de MadMapper)")
            .clicked()
        {
            if let Err(e) = std::fs::create_dir_all(&show.materials_dir) {
                eprintln!("dossier des matériaux : {e}");
            }
            open_folder(&show.materials_dir);
        }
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
            open_in_editor(path);
        }
        if ui.button(format!("{}  Dossier", icon::FOLDER_OPEN)).clicked()
            && let Some(dir) = path.parent()
        {
            open_folder(dir);
        }
    });
}

/// Opens a text file in the system's plain text editor.
pub fn open_in_editor(path: &Path) {
    let result = if cfg!(target_os = "windows") {
        Command::new("notepad").arg(path).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg("-t").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    if let Err(e) = result {
        eprintln!("ouvrir {} : {e}", path.display());
    }
}

/// Shows a folder in the system's file browser.
pub fn open_folder(path: &Path) {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = Command::new(program).arg(path).spawn() {
        eprintln!("ouvrir {} : {e}", path.display());
    }
}
