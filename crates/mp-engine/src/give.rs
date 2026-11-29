//! Giving coins to the party's banker (#98, design §15.4). Every other member gives its
//! coins above `keep` to the banker, by itself, when they share a room and all is calm: no
//! fight, no rest (a give ends one), no walk or routine errand under way. The session says
//! when it's calm; the server says who banks, what to keep, and how many more coins the
//! banker can carry.
//!
//! The game's rules (silvermere `commands/inventory.rs` `give_coins`): `give <n> <coin> to
//! <player>`, `n` at most 32,767, capped at what the receiver can carry (3 coins weigh 1),
//! answered `You gave <who> <n> <coin>` with what went: 0 when it can carry none.
//! `<who> refuses your offer.` is a receiver with NORECEIVE set, and `Why would you want to
//! give to that?` a receiver who isn't here.

use std::time::{Duration, Instant};

use mp_parse::{Event, Item};

use crate::sheet::Coins;

/// The most one `give` moves: the game reads a 16-bit amount.
const MOST: u64 = 32_767;

/// Each coin, highest first, with its value in copper and the word `give` takes.
const COINS: [(&str, u64); 5] = [
    ("runic", 1_000_000),
    ("platinum", 10_000),
    ("gold", 100),
    ("silver", 10),
    ("copper", 1),
];

#[derive(Debug, Clone)]
pub struct GiveSettings {
    /// The member's own first name: a banker gives nothing to itself.
    pub name: String,
    /// How long a give may go unanswered before it's sent again.
    pub retry: Duration,
    /// While holding coins and not seeing the banker, how often to look (a bare Enter
    /// redraws the room, with its `Also here:`).
    pub look_every: Duration,
}

/// One member's giving.
#[derive(Debug)]
pub struct Giver {
    set: GiveSettings,
    banker: Option<String>,
    keep: u64,
    /// How many more coins the banker can carry, from its sheet; unknown is no limit here.
    room: Option<i64>,
    /// The member's coins, as its inventory last showed them, less what it gave since.
    coins: Option<Coins>,
    /// The banker is in the room, as the last room display (and leavings since) showed.
    here: bool,
    /// An `Also here:` came since the last prompt.
    also_here_seen: bool,
    /// Refused, or the banker wasn't there after all: nothing more until the server names
    /// a banker again.
    stopped: bool,
    /// The banker took 0: full, until the server says it has room.
    full: bool,
    /// The give sent and when, until the game answers it.
    asked: Option<(&'static str, Instant)>,
    last_look: Option<Instant>,
    /// Coins moved: the inventory wants reading again.
    inventory_due: bool,
}

impl Giver {
    pub fn new(set: GiveSettings) -> Self {
        Self {
            set,
            banker: None,
            keep: 0,
            room: None,
            coins: None,
            here: false,
            also_here_seen: false,
            stopped: false,
            full: false,
            asked: None,
            last_look: None,
            inventory_due: false,
        }
    }

    /// The server's word: who banks (none: no giving), what to keep in copper, and how many
    /// more coins the banker can carry. A different banker (or the banker gone and back)
    /// tries again after a refusal. Being full ends only when the room goes up, which a
    /// bank run does: a sheet read before the last coins came still shows some room.
    pub fn set_banker(&mut self, banker: Option<String>, keep: u64, room: Option<i64>) {
        let banker = banker.filter(|b| !b.eq_ignore_ascii_case(&self.set.name));
        let other = banker.as_deref().map(str::to_ascii_lowercase)
            != self.banker.as_deref().map(str::to_ascii_lowercase);
        if other {
            self.stopped = false;
            self.full = false;
        } else if let (Some(was), Some(now)) = (self.room, room)
            && now > was
        {
            self.full = false;
        }
        self.banker = banker;
        self.keep = keep;
        self.room = room;
    }

    /// The party's banker, another character, is in the room as far as the last room
    /// display showed (#102: it picks up the coins there).
    pub fn banker_here(&self) -> bool {
        self.banker.is_some() && self.here
    }

    /// The inventory as the game showed it.
    pub fn on_inventory(&mut self, coins: &Coins) {
        self.coins = Some(*coins);
    }

    /// Whether the inventory wants reading again, once: coins went or came.
    pub fn take_inventory_due(&mut self) -> bool {
        std::mem::take(&mut self.inventory_due)
    }

    fn is_banker(&self, who: &str) -> bool {
        self.banker
            .as_deref()
            .is_some_and(|b| b.eq_ignore_ascii_case(who))
    }

    /// The next item the game sent; returns what's worth saying on the card.
    pub fn on_item(&mut self, item: &Item) -> Vec<String> {
        match item {
            Item::Prompt(_) => self.also_here_seen = false,
            Item::Event(Event::AlsoHere { names }) => {
                self.also_here_seen = true;
                self.here = names.iter().any(|n| self.is_banker(n));
            }
            Item::Event(Event::ObviousExits) if !self.also_here_seen => self.here = false,
            Item::Event(Event::Left { who }) if self.is_banker(who) => self.here = false,
            Item::Event(Event::GaveCoins { who, amount, coin }) => {
                self.asked = None;
                self.inventory_due = true;
                let n = u64::try_from(*amount).unwrap_or(0);
                if let Some(c) = &mut self.coins
                    && let Some(held) = slot(c, coin)
                {
                    *held = held.saturating_sub(n);
                }
                if n == 0 {
                    self.full = true;
                    return vec![format!("{who} is full: no more coins until a bank run")];
                }
                return vec![format!("gave {who} {n} {coin}")];
            }
            Item::Event(Event::GotCoins { .. }) => self.inventory_due = true,
            Item::Event(Event::RefusesOffer { who }) => {
                self.asked = None;
                self.stopped = true;
                return vec![format!(
                    "{who} refuses coins: not giving again until it changes"
                )];
            }
            Item::Event(Event::GiveToWhat) if self.asked.is_some() => {
                self.asked = None;
                self.here = false;
                return vec!["the banker isn't here after all".into()];
            }
            _ => {}
        }
        Vec::new()
    }

    /// The next line to send, if any: a give, or a bare Enter to look for the banker.
    /// `calm` is the session's word that nobody fights, the member isn't resting, and no walk
    /// or errand is under way.
    pub fn next(&mut self, now: Instant, calm: bool) -> Option<String> {
        if !calm || self.stopped || self.full || self.room == Some(0) {
            return None;
        }
        let banker = self.banker.clone()?;
        let (coin, n) = self.to_give()?;
        if !self.here {
            let due = self
                .last_look
                .is_none_or(|t| now.duration_since(t) >= self.set.look_every);
            if due {
                self.last_look = Some(now);
                return Some(String::new());
            }
            return None;
        }
        if let Some((_, at)) = self.asked
            && now.duration_since(at) < self.set.retry
        {
            return None;
        }
        self.asked = Some((coin, now));
        Some(format!("give {n} {coin} to {banker}"))
    }

    /// The highest coin with some above `keep`, and how many of it.
    fn to_give(&self) -> Option<(&'static str, u64)> {
        let c = self.coins.as_ref()?;
        let total = c.copper_value();
        let spare = total.checked_sub(self.keep)?;
        for (name, each) in COINS {
            let held = held(c, name);
            let n = held.min(spare / each).min(MOST);
            if n > 0 {
                return Some((name, n));
            }
        }
        None
    }
}

fn held(c: &Coins, coin: &str) -> u64 {
    match coin {
        "runic" => c.runic,
        "platinum" => c.platinum,
        "gold" => c.gold,
        "silver" => c.silver,
        _ => c.copper,
    }
}

/// The count of `coin` (as the game words it), to change.
fn slot<'a>(c: &'a mut Coins, coin: &str) -> Option<&'a mut u64> {
    match coin {
        "platinum" => Some(&mut c.platinum),
        "gold" => Some(&mut c.gold),
        "silver" => Some(&mut c.silver),
        "copper" => Some(&mut c.copper),
        // The realm names its runic coin; anything else the game says is it.
        _ => Some(&mut c.runic),
    }
}
