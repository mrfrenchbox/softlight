//! How the AI names things, read back into the show: a name as the user
//! wrote it (capitals and accents do not matter), or the number shown in
//! the AI's lists (from 1). Fixtures are reached by group name, fixture
//! name or fixture number, or « tous » for every fixture of the show, in
//! group order (the order a click on the Palettes panel plays them in).
//! A name that matches nothing is refused with the lists to look at:
//! nothing is ever guessed.
//!
//! Pure rules on the show, called by `orders.rs` on the window's thread.

use crate::model::Show;

/// What every fixture is called in a request.
const EVERY: [&str; 3] = ["tous", "tout", "all"];

/// A name brought to a plain form: lower case, without accents or spaces
/// around.
#[must_use]
pub fn fold(name: &str) -> String {
    name.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// The place of `wanted` among `names`: by name first, then by its number
/// in the list (from 1). `what` names the list in the refusal (« la
/// scène »), `list` the tool that shows it.
pub fn find<'a>(names: impl Iterator<Item = &'a str>, wanted: &str, what: &str, list: &str) -> Result<usize, String> {
    let names: Vec<&str> = names.collect();
    let folded = fold(wanted);
    if let Some(place) = names.iter().position(|n| fold(n) == folded) {
        return Ok(place);
    }
    match wanted.trim().parse::<usize>() {
        Ok(number) if (1..=names.len()).contains(&number) => Ok(number - 1),
        _ => Err(format!("{what} « {wanted} » est introuvable (voir {list}). Rien n'a été fait.")),
    }
}

/// The fixtures `targets` name, each once, in the order given (a group's
/// in its order). Refused when nothing is named, or when one name matches
/// nothing. `.1`: whether « tous » was among them (the risky looks then
/// need explicit groups, as the panel asks before playing them on all).
pub fn fixtures(show: &Show, targets: &[String]) -> Result<(Vec<usize>, bool), String> {
    if targets.is_empty() {
        return Err("aucun projecteur désigné (« targets » est vide). Rien n'a été fait.".to_owned());
    }
    let mut found: Vec<usize> = Vec::new();
    let mut every = false;
    for target in targets {
        let folded = fold(target);
        let reached: Vec<usize> = if EVERY.contains(&folded.as_str()) {
            every = true;
            crate::tiles::every_fixture(show)
        } else if let Some(group) = show.groups.iter().position(|g| fold(&g.name) == folded) {
            let members: Vec<usize> = show.group_members(group).collect();
            if members.is_empty() {
                return Err(format!("le groupe « {target} » n'a aucun projecteur. Rien n'a été fait."));
            }
            members
        } else {
            vec![find(show.elements.iter().map(|e| e.name.as_str()), target, "Le groupe ou projecteur", "list_groups et list_fixtures")?]
        };
        for i in reached {
            if i < show.elements.len() && !found.contains(&i) {
                found.push(i);
            }
        }
    }
    Ok((found, every))
}

/// The targets as the AI wrote them, for its messages.
#[must_use]
pub fn said(targets: &[String]) -> String {
    targets.iter().map(|t| t.trim()).collect::<Vec<_>>().join(", ")
}
