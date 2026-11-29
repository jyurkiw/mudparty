//! Picking up coins (#102, design §15.7). Coins on the floor show in the room's `You notice
//! ... here.` line. When all is calm (no fight, no rest, no walk), the bot sends `get <coin>`
//! for each kind, and silvermere gives it as many as it can carry. A member whose party's
//! banker is in the room leaves them to the banker, who'd be given them anyway (#98); that
//! keeps it to one `get` in a party's room.

use std::time::{Duration, Instant};

use mp_parse::{Event, Item};

#[derive(Debug)]
pub struct Pickup {
    /// How long a `get` may go unanswered.
    retry: Duration,
    /// The coins the room last showed, by the first word of their name (`silver`).
    lying: Vec<String>,
    /// The `get` out, and when.
    asked: Option<(String, Instant)>,
    /// Coins came: the inventory wants reading.
    inventory_due: bool,
}

impl Pickup {
    pub fn new(retry: Duration) -> Self {
        Self {
            retry,
            lying: Vec::new(),
            asked: None,
            inventory_due: false,
        }
    }

    /// Whether the inventory wants reading again, once: coins were picked up.
    pub fn take_inventory_due(&mut self) -> bool {
        std::mem::take(&mut self.inventory_due)
    }

    /// The next item the game sent.
    pub fn on_item(&mut self, item: &Item) {
        let Item::Event(e) = item else { return };
        match e {
            // The room's items: its coins, `9 copper farthings`, by their coin's first word.
            Event::RoomItems { items } => {
                self.lying = items
                    .iter()
                    .filter_map(|i| {
                        let mut w = i.split_whitespace();
                        w.next()?.parse::<u64>().ok()?;
                        Some(w.next()?.to_ascii_lowercase())
                    })
                    .collect();
                self.lying.dedup();
            }
            Event::PickedUpCoins { coin, .. } | Event::GetNoAny { coin } => {
                let word = coin
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                self.lying.retain(|c| *c != word);
                if matches!(e, Event::PickedUpCoins { .. }) {
                    self.inventory_due = true;
                }
                if self.asked.as_ref().is_some_and(|(w, _)| *w == word) {
                    self.asked = None;
                }
            }
            _ => {}
        }
    }

    /// The next `get`, if any. `calm`: no fight, rest or walk under way. `banker_here`: the
    /// party's banker (not this bot) is in the room, and picks them up itself.
    pub fn next(&mut self, now: Instant, calm: bool, banker_here: bool) -> Option<String> {
        if let Some((word, at)) = &self.asked {
            if now.duration_since(*at) < self.retry {
                return None;
            }
            // No answer: let that coin go.
            let word = word.clone();
            self.lying.retain(|c| *c != word);
            self.asked = None;
        }
        if !calm || banker_here {
            return None;
        }
        let word = self.lying.first()?.clone();
        self.asked = Some((word.clone(), now));
        Some(format!("get {word}"))
    }
}
