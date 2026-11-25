//! Naming and pairing MIDI ports, as pure rules: two ports of the same
//! name get distinct ones (« nanoKONTROL2 », « nanoKONTROL2 #2 », in the
//! order the system lists them), and each input is matched to the output
//! of the same device: the output of the same name, else the first one
//! left whose name asks for the same profile (Korg's nanoKONTROL2 calls
//! its output « CTRL » on a Mac; a Launchpad's second port is
//! « MIDIIN2 (…) » and « MIDIOUT2 (…) » on Windows).
//!
//! Called by the scanning thread of `hub.rs` at each listing.

use crate::backend::Port;

/// The names of `listed`, made unique: the second « X » is « X #2 ».
#[must_use]
pub fn unique_names(listed: &[Port]) -> Vec<String> {
    listed
        .iter()
        .enumerate()
        .map(|(index, port)| {
            let nth = listed.iter().take(index).filter(|p| p.name == port.name).count();
            if nth == 0 { port.name.clone() } else { format!("{} #{}", port.name, nth + 1) }
        })
        .collect()
}

/// For each input (by its unique name), the index of its device's output
/// among `outputs` (unique names too), if one was found. `fits` tells
/// which profile a name asks for (its place in the profile list).
#[must_use]
pub fn pair_outputs(inputs: &[String], outputs: &[String], fits: impl Fn(&str) -> Option<usize>) -> Vec<Option<usize>> {
    let mut taken = vec![false; outputs.len()];
    let mut pairs: Vec<Option<usize>> = inputs
        .iter()
        .map(|input| {
            let same = outputs.iter().position(|output| output == input)?;
            if let Some(slot) = taken.get_mut(same) {
                *slot = true;
            }
            Some(same)
        })
        .collect();
    for (input, pair) in inputs.iter().zip(&mut pairs) {
        if pair.is_some() {
            continue;
        }
        let Some(profile) = fits(input) else { continue };
        let found = outputs.iter().enumerate().find(|(index, output)| !taken.get(*index).copied().unwrap_or(true) && fits(output) == Some(profile));
        if let Some((index, _)) = found {
            if let Some(slot) = taken.get_mut(index) {
                *slot = true;
            }
            *pair = Some(index);
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn two_ports_of_the_same_name_get_their_own() {
        let ports: Vec<Port> = names(&["nanoKONTROL2", "X", "nanoKONTROL2"]).into_iter().enumerate().map(|(i, name)| Port { name, id: i.to_string() }).collect();
        assert_eq!(unique_names(&ports), ["nanoKONTROL2", "X", "nanoKONTROL2 #2"]);
    }

    #[test]
    fn an_input_finds_its_output_by_name_then_by_profile() {
        let inputs = names(&["LPMiniMK3 MIDI", "MIDIIN2 (LPMiniMK3 MIDI)", "nanoKONTROL2 SLIDER/KNOB", "Clavier"]);
        let outputs = names(&["Synthé", "LPMiniMK3 MIDI", "nanoKONTROL2 CTRL", "MIDIOUT2 (LPMiniMK3 MIDI)"]);
        let fits = |name: &str| {
            if name.contains("LPMiniMK3") {
                Some(1)
            } else if name.contains("nanoKONTROL2") {
                Some(2)
            } else {
                None
            }
        };
        assert_eq!(pair_outputs(&inputs, &outputs, fits), [Some(1), Some(3), Some(2), None]);
    }

    #[test]
    fn an_output_is_given_to_one_input_only() {
        let inputs = names(&["A", "B"]);
        let outputs = names(&["C"]);
        assert_eq!(pair_outputs(&inputs, &outputs, |_| Some(0)), [Some(0), None]);
        assert_eq!(pair_outputs(&inputs, &outputs, |_| None), [None, None]);
    }
}
