//! The canvas show's media library: the user's own materials (shader
//! files in their folder, read again when one changes), finding an entry
//! by name, and duplicating one to use the same media with other
//! settings.
//!
//! Called on the user's actions in the panels and, for the materials, by
//! the window once a second (`user_materials_loaded`, then
//! `media::scan_user_shaders` without the application's lock, then
//! `apply_user_materials`).

use super::*;

impl Show {
    /// Reloads the user's shaders whose file changed (every library entry
    /// of the file, variants included), adds new ones and marks deleted
    /// ones, keeping every library index in place. It lists the folder and
    /// reads files: for a show being opened or a material just made. Every
    /// second the window does the same in three steps, the disk part
    /// without the application's lock (`user_materials_loaded`,
    /// `media::scan_user_shaders`, `apply_user_materials`).
    pub fn reload_user_materials(&mut self) {
        media::reload_user_shaders(&mut self.library, &self.materials_dir);
    }

    /// What the library holds of the user's materials: all that reading
    /// their folder again needs (`media::scan_user_shaders`). Cheap.
    #[must_use]
    pub fn user_materials_loaded(&self) -> media::LoadedShaders {
        media::loaded_user_shaders(&self.library, &self.materials_dir)
    }

    /// Puts in the library what reading the materials folder found.
    pub fn apply_user_materials(&mut self, scan: media::ShaderScan) {
        media::apply_user_shaders(&mut self.library, &self.materials_dir, scan);
    }

    /// Writes a new material from the template in the user's folder and
    /// selects it. Returns its path.
    pub fn new_user_material(&mut self) -> std::io::Result<std::path::PathBuf> {
        std::fs::create_dir_all(&self.materials_dir)?;
        let path = (1..)
            .map(|n| self.materials_dir.join(format!("mon-materiau-{n}.fs")))
            .find(|p| !p.exists())
            .unwrap_or_else(|| self.materials_dir.join("mon-materiau.fs"));
        std::fs::write(&path, crate::builtin_shaders::TEMPLATE)?;
        self.reload_user_materials();
        if let Some(index) = self.library.iter().position(|m| m.user_file() == Some(path.as_path())) {
            self.focus = Focus::Media(index);
        }
        Ok(path)
    }

    /// Index of a library entry by name.
    #[must_use]
    pub fn find_media(&self, name: &str) -> Option<usize> {
        self.library.iter().position(|m| m.name == name)
    }

    /// A copy of a library entry, to use the same media with other settings.
    pub fn duplicate_media(&mut self, media: usize) {
        let Some(mut copy) = self.library.get(media).cloned() else { return };
        copy.name = format!("{} (variante)", copy.name);
        self.library.push(copy);
        self.focus = Focus::Media(self.library.len() - 1);
    }
}
