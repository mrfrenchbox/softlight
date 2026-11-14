//! Spike 4 — GDTF import.
//!
//! Usage: spike-gdtf <file.gdtf>... | <folder>
//! For each file, prints the fixture identity, every DMX mode with its
//! channels and attributes, the wheels, the geometry count, the parse time
//! and the validation issues. With no argument, reads the bundled sample.
#![allow(clippy::print_stdout)] // A command-line spike reports on stdout.

use std::error::Error;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Instant;

use gdtf::GdtfFile;
use gdtf::dmx_mode::DmxMode;
use gdtf::fixture_type::FixtureType;

const SAMPLE: &str = "spikes/gdtf-import/Generic@RGBW8@test.gdtf";

fn main() -> Result<(), Box<dyn Error>> {
    let files = input_files()?;
    let mut failures = 0usize;
    for path in &files {
        if let Err(e) = report_file(path) {
            failures += 1;
            println!("FAILED {}: {e}", path.display());
        }
    }
    println!("\n{} file(s), {} failure(s)", files.len(), failures);
    Ok(())
}

fn input_files() -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if args.is_empty() {
        return Ok(vec![PathBuf::from(SAMPLE)]);
    }
    let mut files = Vec::new();
    for arg in args {
        if arg.is_dir() {
            for entry in std::fs::read_dir(&arg)? {
                let path = entry?.path();
                if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("gdtf"))
                {
                    files.push(path);
                }
            }
        } else {
            files.push(arg);
        }
    }
    files.sort();
    Ok(files)
}

fn report_file(path: &Path) -> Result<(), Box<dyn Error>> {
    println!("\n=== {}", path.display());
    let started = Instant::now();
    let mut gdtf = GdtfFile::new(File::open(path)?)?;
    let parse_ms = started.elapsed().as_secs_f64() * 1000.0;
    for fixture in &gdtf.description.fixture_types {
        report_fixture(fixture);
    }
    let issues = gdtf.validate();
    println!(
        "parse time: {parse_ms:.1} ms, validation issues: {}",
        issues.errors.len()
    );
    for issue in issues.errors.iter().take(5) {
        println!("  issue: {issue}");
    }
    Ok(())
}

fn report_fixture(fixture: &FixtureType) {
    let name = fixture.name.as_ref().map_or("?", |n| n.as_ref());
    println!(
        "fixture: {} / {} ({})",
        fixture.manufacturer, name, fixture.long_name
    );
    println!(
        "geometries (top level): {}, models: {}, wheels: {}",
        fixture.geometries.len(),
        fixture.models.len(),
        fixture.wheels.len()
    );
    for wheel in &fixture.wheels {
        let wheel_name = wheel.name.as_ref().map_or("?", |n| n.as_ref());
        let slots: Vec<&str> = wheel
            .slots
            .iter()
            .map(|s| s.name.as_ref().map_or("?", |n| n.as_ref()))
            .collect();
        println!("  wheel {wheel_name}: {}", slots.join(", "));
    }
    for mode in &fixture.dmx_modes {
        report_mode(mode);
    }
}

fn report_mode(mode: &DmxMode) {
    let mode_name = mode.name.as_ref().map_or("?", |n| n.as_ref());
    let footprint = mode
        .dmx_channels
        .iter()
        .filter_map(|c| c.offset.as_ref())
        .flat_map(|offsets| offsets.iter().copied())
        .max()
        .unwrap_or(0);
    println!(
        "mode {mode_name}: {} channel(s), footprint {footprint}",
        mode.dmx_channels.len()
    );
    for channel in &mode.dmx_channels {
        let offsets = channel
            .offset
            .as_ref()
            .map_or_else(|| "virtual".to_owned(), |o| format!("{o:?}"));
        let attribute = channel
            .logical_channels
            .first()
            .map_or_else(|| "?".to_owned(), |l| l.attribute.to_string());
        let functions: usize = channel
            .logical_channels
            .iter()
            .map(|l| l.channel_functions.len())
            .sum();
        println!(
            "  {offsets:<10} {attribute:<24} geometry={} functions={functions}",
            channel.geometry
        );
    }
}
