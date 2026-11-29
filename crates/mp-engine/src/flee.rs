//! The low-HP escape (#16): below `flee_below` while under attack, the bot steps out of the
//! room. silvermere has no flee command: walking out of a room breaks the bot's own combat
//! off (`move_user`'s `kill_autocombat`), though a monster may follow. The way the bot came
//! is tried first, then each obvious exit in turn when a step doesn't take it out (a closed
//! door, a guard). While it's low, the combat engine starts nothing new (see
//! [`crate::Combat::set_fleeing`]), so a rest can take over once it's away.

use std::time::{Duration, Instant};

use mp_config::Amount;
use mp_parse::Vitals;

const WORDS: [&str; 10] = [
    "north",
    "south",
    "east",
    "west",
    "northeast",
    "northwest",
    "southeast",
    "southwest",
    "up",
    "down",
];

#[derive(Debug)]
pub struct Flee {
    below: Amount,
    /// How long a step may go without taking the bot out before the next exit is tried.
    retry: Duration,
    /// The room a step was last tried from, when, and the exits tried there.
    tried: Option<((u32, u32), Instant, Vec<u8>)>,
}

impl Flee {
    pub fn new(below: Amount, retry: Duration) -> Self {
        Self {
            below,
            retry,
            tried: None,
        }
    }

    /// HP is below the line.
    pub fn low(&self, v: Option<&Vitals>) -> bool {
        let Some(v) = v else { return false };
        match self.below {
            Amount::Points(n) => v.hp < n,
            Amount::Percent(p) => v
                .max_hp
                .is_some_and(|max| i64::from(v.hp) * 100 < i64::from(p) * i64::from(max)),
        }
    }

    /// The step to take now, if any: below the line and under attack, the way it came
    /// (`back`, a direction number) or the next obvious exit not yet tried here.
    pub fn next(
        &mut self,
        v: Option<&Vitals>,
        attacked: bool,
        here: Option<(u32, u32)>,
        back: Option<u8>,
        exits: &[u8],
        now: Instant,
    ) -> Option<String> {
        if !attacked || !self.low(v) {
            return None;
        }
        let here = here?;
        let mut tried = match self.tried.take() {
            // A step out of here was just tried: wait for it, then the next exit.
            Some((room, at, tried)) if room == here => {
                if now.duration_since(at) < self.retry {
                    self.tried = Some((room, at, tried));
                    return None;
                }
                tried
            }
            _ => Vec::new(),
        };
        let dir = back
            .filter(|d| exits.contains(d) && !tried.contains(d))
            .or_else(|| exits.iter().copied().find(|d| !tried.contains(d)))
            .or_else(|| {
                // Every exit tried: round again.
                tried.clear();
                back.or_else(|| exits.first().copied())
            })?;
        tried.push(dir);
        self.tried = Some((here, now, tried));
        WORDS.get(usize::from(dir)).map(|w| (*w).to_owned())
    }
}
