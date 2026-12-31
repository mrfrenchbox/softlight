//! A made-up NDI runtime, for the tests of this crate and of the
//! application: `tests/fake/runtime.rs`, built once per process with
//! `rustc`, then loaded as the real one is. Nothing reaches the network.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use crate::raw::Ndi;

/// The made-up runtime; `None` when `rustc` cannot build it here.
#[must_use]
pub fn runtime() -> Option<Ndi> {
    static BUILT: OnceLock<Option<Ndi>> = OnceLock::new();
    BUILT.get_or_init(|| build().map_err(|e| eprintln!("faux NDI : {e}")).ok()).clone()
}

fn build() -> Result<Ndi, String> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake/runtime.rs");
    let folder = std::env::temp_dir().join(format!("softlight-faux-ndi-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join(format!("{}faux_ndi{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX));
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let built = Command::new(rustc).args(["--edition", "2024", "--crate-type", "cdylib", "--crate-name", "faux_ndi", "-O", "-C", "debug-assertions=on", "-o"]).arg(&file).arg(&source).output();
    let built = built.map_err(|e| e.to_string())?;
    let loaded = if built.status.success() { Ndi::load(&file) } else { Err(String::from_utf8_lossy(&built.stderr).into_owned()) };
    // Loaded, it no longer needs its file (Windows keeps it: left there).
    let _ = std::fs::remove_dir_all(&folder);
    loaded
}
