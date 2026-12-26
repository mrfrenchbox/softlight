//! Who may enter: the six-digit code shown by softlight, the phones paired
//! with it and the secret each one keeps (its token). A code is used once;
//! five wrong ones close the door for `LOCKED_FOR` and change it, so
//! trying them all would take years.
//!
//! Plain state without threads: `server` keeps one behind a lock.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Wrong codes accepted before the door closes for a while.
const MAX_WRONG: u32 = 5;
/// How long it then stays closed.
const LOCKED_FOR: Duration = Duration::from_secs(30);
/// Codes go from 000000 to this one, excluded.
const CODES: u32 = 1_000_000;
/// Phones remembered at most; the one paired longest ago goes first.
const MAX_PHONES: usize = 32;

/// A paired phone's number, the same from one launch to the next.
pub type PhoneId = u32;

/// A paired phone, as softlight keeps it on the computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phone {
    /// Its number.
    pub id: PhoneId,
    /// The name it gave.
    pub name: String,
    /// The secret it answers with. Only softlight and the phone know it.
    pub token: String,
    /// Lent to a guest: no blackout.
    #[serde(default)]
    pub guest: bool,
}

/// Why a phone was not paired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Not the code shown.
    WrongCode,
    /// Too many wrong codes: later.
    Locked,
    /// The system gives no random numbers.
    NoRandom,
}

/// The code of the moment and the phones that may enter.
#[derive(Debug)]
pub struct Desk {
    code: u32,
    wrong: u32,
    locked_until: Option<Instant>,
    phones: Vec<Phone>,
    /// The phones changed since `take_changed`.
    changed: bool,
}

impl Desk {
    /// The phones paired before, and a new code.
    pub fn new(phones: Vec<Phone>) -> Result<Self, String> {
        let code = new_code().ok_or("le système ne donne pas de nombre au hasard")?;
        Ok(Self { code, wrong: 0, locked_until: None, phones, changed: false })
    }

    /// The code to type, with its zeros.
    pub fn code(&self) -> String {
        format!("{:06}", self.code)
    }

    /// Pairs a phone that typed `code` at `now`.
    pub fn pair(&mut self, code: &str, name: &str, now: Instant) -> Result<Phone, Refusal> {
        if self.locked_until.is_some_and(|until| now < until) {
            return Err(Refusal::Locked);
        }
        self.locked_until = None;
        let typed: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        if !same(&typed, &self.code()) {
            self.wrong += 1;
            if self.wrong >= MAX_WRONG {
                self.wrong = 0;
                self.locked_until = Some(now + LOCKED_FOR);
                self.code = new_code().ok_or(Refusal::NoRandom)?;
            }
            return Err(Refusal::WrongCode);
        }
        let token = new_token().ok_or(Refusal::NoRandom)?;
        self.code = new_code().ok_or(Refusal::NoRandom)?;
        self.wrong = 0;
        let id = self.phones.iter().map(|p| p.id).max().unwrap_or(0).saturating_add(1);
        let phone = Phone { id, name: name.to_owned(), token, guest: false };
        if self.phones.len() >= MAX_PHONES {
            self.phones.remove(0);
        }
        self.phones.push(phone.clone());
        self.changed = true;
        Ok(phone)
    }

    /// The phone whose secret is `token`.
    pub fn known(&self, token: &str) -> Option<&Phone> {
        // Every phone is compared, so the time taken says nothing.
        self.phones.iter().fold(None, |found, phone| if same(&phone.token, token) { Some(phone) } else { found })
    }

    /// The phone numbered `id`, while it is paired.
    pub fn phone(&self, id: PhoneId) -> Option<&Phone> {
        self.phones.iter().find(|p| p.id == id)
    }

    /// Every paired phone.
    pub fn phones(&self) -> &[Phone] {
        &self.phones
    }

    /// Takes a phone's right to enter away.
    pub fn remove(&mut self, id: PhoneId) {
        let before = self.phones.len();
        self.phones.retain(|p| p.id != id);
        self.changed |= self.phones.len() != before;
    }

    /// Lends a phone to a guest, or not.
    pub fn set_guest(&mut self, id: PhoneId, guest: bool) {
        if let Some(phone) = self.phones.iter_mut().find(|p| p.id == id && p.guest != guest) {
            phone.guest = guest;
            self.changed = true;
        }
    }

    /// The phones, when they changed since the last call: to be saved.
    pub fn take_changed(&mut self) -> Option<Vec<Phone>> {
        std::mem::take(&mut self.changed).then(|| self.phones.clone())
    }
}

/// Compares two secrets without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

/// A code at random, every one as likely.
fn new_code() -> Option<u32> {
    // Above the last whole round of codes, some would come more often.
    let fair = u32::MAX - u32::MAX % CODES;
    (0..64).find_map(|_| getrandom::u32().ok().filter(|n| *n < fair)).map(|n| n % CODES)
}

/// 128 bits at random, in hexadecimal.
fn new_token() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(desk: &Desk) -> String {
        format!("{:06}", (desk.code + 1) % CODES)
    }

    #[test]
    fn the_code_pairs_once_and_the_token_is_then_known() {
        let mut desk = Desk::new(Vec::new()).unwrap();
        let code = desk.code();
        assert_eq!(code.len(), 6);
        let spaced = format!("{} {}", &code[..3], &code[3..]);
        let phone = desk.pair(&spaced, "Pixel", Instant::now()).unwrap();
        assert_eq!(phone.token.len(), 32);
        assert_eq!(desk.known(&phone.token).map(|p| p.name.as_str()), Some("Pixel"));
        assert_eq!(desk.known(""), None);
        assert!(!phone.guest);
        if desk.code() != code {
            assert_eq!(desk.pair(&code, "Autre", Instant::now()), Err(Refusal::WrongCode), "used once");
        }
        assert_eq!(desk.take_changed().map(|p| p.len()), Some(1));
        assert_eq!(desk.take_changed(), None);
    }

    #[test]
    fn five_wrong_codes_close_the_door_for_a_while_and_change_the_code() {
        let mut desk = Desk::new(Vec::new()).unwrap();
        let now = Instant::now();
        for _ in 0..MAX_WRONG {
            let code = wrong(&desk);
            assert_eq!(desk.pair(&code, "x", now), Err(Refusal::WrongCode));
        }
        let code = desk.code();
        assert_eq!(desk.pair(&code, "x", now), Err(Refusal::Locked), "even the right one");
        assert!(desk.pair(&code, "x", now + LOCKED_FOR).is_ok());
    }

    #[test]
    fn a_phone_removed_no_longer_enters_and_numbers_stay_apart() {
        let mut desk = Desk::new(Vec::new()).unwrap();
        let pair = |desk: &mut Desk, name: &str| {
            let code = desk.code();
            desk.pair(&code, name, Instant::now()).unwrap()
        };
        let (a, b) = (pair(&mut desk, "A"), pair(&mut desk, "B"));
        assert_ne!((a.id, &a.token), (b.id, &b.token));
        desk.set_guest(b.id, true);
        assert!(desk.phone(b.id).unwrap().guest);
        desk.remove(a.id);
        assert_eq!((desk.known(&a.token), desk.phones().len()), (None, 1));
        for n in 0..MAX_PHONES + 3 {
            pair(&mut desk, &n.to_string());
        }
        assert_eq!(desk.phones().len(), MAX_PHONES, "the oldest went");
    }
}
