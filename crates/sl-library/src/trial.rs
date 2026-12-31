//! Reads every sheet of a copy of a free library, for the tests run by
//! hand: which are refused, and what is reported most.

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn files(folder: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            files(&path, extension, found);
        } else if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
}

/// Reads them all and prints what went wrong; panics when more than one in
/// a hundred is refused.
pub fn every_sheet(extension: &str) {
    let Some(folder) = std::env::var_os("SOFTLIGHT_FICHES") else { return };
    let mut paths = Vec::new();
    files(Path::new(&folder), extension, &mut paths);
    let (mut refused, mut modes, mut kinds) = (0usize, 0usize, BTreeMap::<String, usize>::new());
    for path in &paths {
        match crate::read_file(path) {
            Ok(sheet) => {
                modes += sheet.fixture_type.modes.len();
                for warning in sheet.warnings {
                    let kind = warning.split_once(" : ").map_or(warning.as_str(), |(_, w)| w).replace(|c: char| c.is_ascii_digit(), "");
                    *kinds.entry(kind.split('(').next().unwrap_or_default().to_owned()).or_default() += 1;
                    if std::env::var_os("SOFTLIGHT_DETAILS").is_some() {
                        println!("{} : {warning}", path.display());
                    }
                }
            }
            // Another sheet's old name, or a file that is no sheet.
            Err(why) if why.to_string().contains("renvoie") || why.to_string().contains("missing field `name`") => {}
            Err(why) => {
                refused += 1;
                println!("REFUSÉ {} : {why}", path.display());
            }
        }
    }
    println!("{} fiches, {modes} modes, {refused} refusées", paths.len());
    for (kind, count) in kinds {
        println!("{count:5}  {kind}");
    }
    assert!(refused * 100 <= paths.len(), "{refused} refused");
}
