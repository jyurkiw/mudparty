//! The party as the web page shows it (design §6.8): one card per character, kept up to
//! date from the bots' reports.

use std::collections::{BTreeMap, VecDeque};

use mp_config::{Automation, CharacterConfig, PartyRole};

use crate::findings::Finding;
use crate::history::Position;
use mp_engine::{
    AutoState, Inventory, KnownSpell, Offline, Purchase, Report, SessionState, SheetPart, Status,
};
use mp_parse::{Rest, Vitals};
use serde::Serialize;

/// How many of a bot's last events its card shows.
const EVENTS: usize = 8;

/// One character's card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    pub name: String,
    pub class: Option<String>,
    /// The main character: played in MudPlay, never started as a bot.
    pub main: bool,
    /// It has a login, so it can run as a headless bot.
    pub bot: bool,
    /// It has a session now.
    pub running: bool,
    /// It has a login and a password set, so the Characters page can log it in (#131).
    pub can_log_in: bool,
    /// Status shows it (#131, design §17.2): it has a session, it's the main character, or
    /// it went offline by itself (its login failed, it was taken over, its link dropped) and
    /// hasn't been dismissed, so the reason isn't lost.
    pub in_play: bool,
    /// Who drives the session: `engine` (a headless bot), `seat` (MudPlay), or
    /// `unattended` (MudPlay dropped; the character stays in the game, idle).
    pub driver: Option<&'static str>,
    /// `offline`, `connecting`, `logging_in`, `reconnecting`, `logging_off`, or in the game
    /// `fighting`, `resting` or `meditating` (as the prompt says, or the rest engine; #104),
    /// `waiting` (held by a `@wait`) or `idle`.
    pub mode: &'static str,
    pub vitals: Option<CardVitals>,
    pub room: Option<CardRoom>,
    pub target: Option<String>,
    /// The attack going at the target: a cast code, or `melee`.
    pub tier: Option<String>,
    pub automation: CardAutomation,
    /// Where joining the leader's party stands.
    pub party: Option<String>,
    /// The party file it's in, by file name without `.yaml` (#132, design §17.4).
    pub party_file: Option<String>,
    /// The leader its session set out to join when it logged in, if any (#133).
    pub session_leader: Option<String>,
    /// The leader it would join at its next login: its party file's, or for a character in
    /// no party its own `party.leader` (#133). Unlike `session_leader`, it follows the
    /// files, so the page can say a member in play takes a move at its next login.
    pub next_leader: Option<String>,
    /// Why the bot last went offline.
    pub offline: Option<String>,
    /// The file doesn't read, or isn't read at all (a `.yml`); a running bot keeps its old
    /// config.
    pub config_error: Option<String>,
    /// The file's traps (#93), by level, as last read.
    pub findings: Vec<Finding>,
    /// The last few things it did, oldest first. A line sent to the game starts `> `.
    pub events: VecDeque<String>,
    /// Lines typed on the page for a seated character, waiting for the user's line in
    /// MudPlay to finish.
    pub queued: Vec<String>,
    /// Where a walk stands: `walking to 1/2141, step 2 of 4`, `arrived`, `walk failed: …`.
    pub walk: Option<String>,
    /// The rooms its walk has still to go through, the destination last (#69).
    pub route: Vec<(u32, u32)>,
    /// Where the routine is: `camping`, `going to rest`, `going to Small Cavern` (#53).
    pub routine: Option<String>,
    /// Where it was last known to be, for a rescue (from `mudparty.sqlite`).
    pub last_position: Option<Position>,
    /// Its character sheet (#10), as last read; kept while it's offline.
    pub sheet: CardSheet,
    #[serde(skip)]
    state: Option<SessionState>,
    #[serde(skip)]
    resting: bool,
    /// Offline by itself, and not dismissed yet.
    #[serde(skip)]
    kept: bool,
    /// Its own file's `party.leader`, unless it leads: its leader when it's in no party.
    #[serde(skip)]
    pub(crate) own_leader: Option<String>,
    /// Events ever added, so the server can tell which are new (for the text history).
    #[serde(skip)]
    events_total: u64,
}

/// A character's sheet parts (#10), each as the game last showed it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CardSheet {
    pub status: Option<Status>,
    pub inventory: Option<Inventory>,
    /// How many more coins it could carry, from the inventory's weight line.
    pub coins_room: Option<i64>,
    /// Their coins' value in copper, worked out from the coins carried.
    pub coins_value: Option<u64>,
    /// Experience, for the XP bar: from `exp`, kept up by the kills since.
    pub exp: Option<CardExp>,
    /// What its last bankbook showed on deposit, in copper (#99).
    pub banked: Option<u64>,
    /// What it holds as the party's banker for members not in the room (#100).
    pub held: Vec<Purchase>,
    /// What it carries as the party's banker to sell at the next shop that buys it (#100).
    pub to_sell: Vec<String>,
    /// The spells (or kai powers) it knows, from `spells` (#10).
    pub spells: Option<Vec<KnownSpell>>,
}

/// Experience, as the XP bar shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CardExp {
    pub exp: i64,
    pub level: u32,
    /// Still needed for the next level; 0 when it can train.
    pub left: i64,
    /// The next level's total.
    pub need: i64,
    /// Held over needed, as `exp`'s `[pct%]`.
    pub pct: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CardVitals {
    pub hp: i32,
    pub max_hp: Option<i32>,
    pub mp: Option<i32>,
    pub max_mp: Option<i32>,
    /// `standing`, `resting` or `meditating`.
    pub rest: &'static str,
    /// `sheet` when a maximum the prompt doesn't show was read off the character sheet
    /// (#96); none when every maximum shown is the prompt's own.
    pub max_from: Option<&'static str>,
}

/// Fills a maximum the prompt doesn't show from the character sheet's (#96), marking it as
/// from the sheet. The prompt's own always wins, and an MP maximum is filled only when the
/// prompt shows MP at all. Without a sheet the maximum stays unknown: never guessed.
pub fn fill_max(v: &mut CardVitals, sheet_max_hp: Option<i64>, sheet_max_mp: Option<i64>) {
    let narrow = |n: Option<i64>| n.and_then(|n| i32::try_from(n).ok()).filter(|n| *n > 0);
    if v.max_hp.is_none()
        && let Some(m) = narrow(sheet_max_hp)
    {
        v.max_hp = Some(m);
        v.max_from = Some("sheet");
    }
    if v.mp.is_some()
        && v.max_mp.is_none()
        && let Some(m) = narrow(sheet_max_mp)
    {
        v.max_mp = Some(m);
        v.max_from = Some("sheet");
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardRoom {
    pub map: u32,
    pub room: u32,
    /// From the game data; `None` for a room it doesn't have.
    pub name: Option<String>,
    /// The kind of its shop, from the compiled room files (`weapons`, `general`, `bank`),
    /// if it is one.
    pub shop: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardAutomation {
    pub combat: bool,
    pub nuke: bool,
    pub rest: bool,
    pub all_off: bool,
    pub stopped: bool,
    pub held_by: Vec<String>,
}

impl From<Automation> for CardAutomation {
    fn from(a: Automation) -> Self {
        Self {
            combat: a.combat,
            nuke: a.nuke,
            rest: a.rest,
            all_off: false,
            stopped: false,
            held_by: Vec::new(),
        }
    }
}

impl From<AutoState> for CardAutomation {
    fn from(a: AutoState) -> Self {
        Self {
            combat: a.combat,
            nuke: a.nuke,
            rest: a.rest,
            all_off: a.all_off,
            stopped: a.stopped,
            held_by: a.held_by,
        }
    }
}

impl Card {
    pub fn new(c: &CharacterConfig, main: bool) -> Self {
        let mut card = Self::blank(&c.name, main);
        card.configure(c, false);
        card
    }

    /// The card for a file that doesn't read, from the file's name (#93): it says why, from
    /// the start, rather than the file going unseen.
    pub fn unread(name: &str, main: bool, why: String) -> Self {
        let mut card = Self::blank(name, main);
        card.config_error = Some(why);
        card
    }

    fn blank(name: &str, main: bool) -> Self {
        Self {
            name: name.to_owned(),
            class: None,
            main,
            bot: false,
            running: false,
            can_log_in: false,
            in_play: main,
            driver: None,
            mode: "offline",
            vitals: None,
            room: None,
            target: None,
            tier: None,
            automation: Automation::default().into(),
            party: None,
            party_file: None,
            session_leader: None,
            next_leader: None,
            offline: None,
            config_error: None,
            findings: Vec::new(),
            events: VecDeque::new(),
            queued: Vec::new(),
            walk: None,
            route: Vec::new(),
            routine: None,
            last_position: None,
            sheet: CardSheet::default(),
            state: None,
            resting: false,
            kept: false,
            own_leader: None,
            events_total: 0,
        }
    }

    /// What the card shows from the character's file; `password_set` says whether
    /// `secrets.yaml` has a password for its account.
    pub fn configure(&mut self, c: &CharacterConfig, password_set: bool) {
        self.class = c.class.clone();
        self.bot = c.login.is_some();
        self.can_log_in = self.bot && password_set;
        self.own_leader = c
            .party
            .leader
            .clone()
            .filter(|_| c.party.role != PartyRole::Leader);
        if self.party_file.is_none() {
            self.next_leader = self.own_leader.clone();
        }
        if !self.running {
            self.automation = c.automation.into();
        }
        self.config_error = None;
    }

    /// A session started: a fresh one, so nothing of the last one is current.
    pub fn started(&mut self, automation: Automation, seated: bool) {
        self.running = true;
        self.kept = false;
        self.in_play = true;
        self.driver = Some(if seated { "seat" } else { "engine" });
        self.state = Some(SessionState::Connecting);
        self.vitals = None;
        self.room = None;
        self.target = None;
        self.tier = None;
        self.party = None;
        self.offline = None;
        self.resting = false;
        self.queued.clear();
        self.automation = automation.into();
        self.event(
            if seated {
                "MudPlay attached"
            } else {
                "started"
            }
            .into(),
        );
        self.refresh();
    }

    pub fn event(&mut self, e: String) {
        if self.events.len() == EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(e);
        self.events_total += 1;
    }

    /// How many events it has ever had.
    /// Takes an offline card off Status (the ✕, #131). A card with a session stays.
    pub fn dismiss(&mut self) -> Result<(), String> {
        if self.running {
            return Err(format!("{} is in play: log it out first", self.name));
        }
        self.kept = false;
        self.in_play = self.main;
        Ok(())
    }

    pub fn events_total(&self) -> u64 {
        self.events_total
    }

    /// The events added since it had `total`, oldest first (as many as it still keeps).
    pub fn events_since(&self, total: u64) -> Vec<String> {
        let new = usize::try_from(self.events_total.saturating_sub(total)).unwrap_or(usize::MAX);
        let skip = self.events.len().saturating_sub(new);
        self.events.iter().skip(skip).cloned().collect()
    }

    /// One report from the bot. `room_name` looks a room up in the game data.
    pub fn report(&mut self, r: &Report, room_name: impl Fn(u32, u32) -> Option<String>) {
        match r {
            Report::State(s) => {
                match s {
                    SessionState::InGame => self.event("in the game".into()),
                    SessionState::Reconnecting { after } => {
                        self.event(format!("link lost; again in {}s", after.as_secs()));
                    }
                    SessionState::Offline(off) => {
                        self.running = false;
                        self.driver = None;
                        self.queued.clear();
                        self.target = None;
                        self.tier = None;
                        self.resting = false;
                        let why = offline_text(off);
                        self.event(format!("offline: {why}"));
                        self.offline = Some(why);
                        // Logged off as asked, or the server going: nothing to keep.
                        self.kept = !matches!(off, Offline::LoggedOff | Offline::Dropped);
                        self.in_play = self.main || self.kept;
                    }
                    _ => {}
                }
                self.state = Some(s.clone());
            }
            Report::Vitals(v) => {
                self.vitals = Some(vitals(v));
                self.fill_max();
            }
            Report::Note(note) => self.event(note.clone()),
            Report::Banked(c) => self.sheet.banked = Some(*c),
            // The server acts on it; nothing on the card.
            Report::BankAsked | Report::ShopAsked | Report::Handed { .. } | Report::SoldDone(_) => {
            }
            Report::GotItem { from, item } => self.event(format!("got {item} from {from}")),
            Report::Held(held) => self.sheet.held = held.clone(),
            Report::Route(r) => self.route = r.clone(),
            Report::ConfigWaiting { rev } => {
                self.event(format!(
                    "config {} waits for a safe point",
                    &rev[..rev.len().min(8)]
                ));
            }
            Report::ConfigApplied { rev } => {
                self.config_error = None;
                self.event(format!("config {}", &rev[..rev.len().min(8)]));
            }
            Report::Sent(line) => self.event(format!("> {line}")),
            Report::Party(p) => {
                let p = format!("{p:?}");
                self.event(format!("party: {p}"));
                self.party = Some(p);
            }
            Report::Resting(on) => {
                self.resting = *on;
                self.event(if *on { "resting" } else { "rested" }.into());
            }
            Report::Automation(a) => self.automation = a.clone().into(),
            Report::Exp(x) => {
                self.sheet.exp = Some(CardExp {
                    exp: x.exp,
                    level: x.level,
                    left: x.left,
                    need: x.need,
                    pct: x.pct(),
                });
            }
            // For the page that asked, and the text history: not the card.
            Report::Captured(_) | Report::History(_) => {}
            Report::Sheet(SheetPart::Status(s)) => {
                self.sheet.status = Some((**s).clone());
                self.fill_max();
            }
            Report::Sheet(SheetPart::Inventory(i)) => {
                self.sheet.coins_room = i.coins_room();
                self.sheet.coins_value = Some(i.coins.copper_value());
                self.sheet.inventory = Some((**i).clone());
            }
            Report::Sheet(SheetPart::Spells { list }) => self.sheet.spells = Some(list.clone()),
            Report::Fight { target, tier } => {
                if target.is_some() && *target != self.target {
                    self.event(format!("fighting {}", target.as_deref().unwrap_or("")));
                }
                self.target = target.clone();
                self.tier = tier.clone();
            }
            Report::Queued(q) => self.queued = q.clone(),
            Report::Walk(w) => {
                use mp_engine::WalkState as W;
                let text = match w {
                    W::Locating => "walking: finding where it is".to_owned(),
                    W::Walking { step, of } => format!("walking: step {step} of {of}"),
                    W::Paused => "walking: paused for a fight".to_owned(),
                    W::Arrived => "arrived".to_owned(),
                    W::Failed(why) => format!("walk failed: {why}"),
                };
                if matches!(w, W::Arrived | W::Failed(_)) {
                    self.event(text.clone());
                }
                self.walk = Some(text);
            }
            Report::RoutineNote(note) => self.event(format!("routine: {note}")),
            Report::Routine(part) => {
                let text = part.to_string();
                self.event(format!("routine: {text}"));
                self.routine = Some(text);
            }
            Report::Unattended => {
                self.driver = Some("unattended");
                self.event("MudPlay left; staying online".into());
            }
            Report::Room { map, room } => {
                self.room = Some(CardRoom {
                    map: *map,
                    room: *room,
                    name: room_name(*map, *room),
                    shop: None,
                });
            }
        }
        self.refresh();
    }

    /// The sheet's maximums, where the prompt shows none (#96).
    fn fill_max(&mut self) {
        let Some(v) = &mut self.vitals else { return };
        let st = self.sheet.status.as_ref();
        let hp = st.map(|s| s.max_hp);
        let mp = st.and_then(|s| s.magic.as_ref()).map(|m| m.max_mp);
        fill_max(v, hp, mp);
    }

    fn refresh(&mut self) {
        self.mode = match (&self.state, self.running) {
            (_, false) => "offline",
            (Some(SessionState::InGame), true) => {
                // The prompt's `%r` says so whoever started the rest: the rest engine, a
                // `rest` typed by hand, or the game (#104).
                let prompt = self.vitals.as_ref().map(|v| v.rest);
                if self.target.is_some() {
                    "fighting"
                } else if prompt == Some("meditating") {
                    "meditating"
                } else if self.resting || prompt == Some("resting") {
                    "resting"
                } else if !self.automation.held_by.is_empty() {
                    "waiting"
                } else {
                    "idle"
                }
            }
            (Some(SessionState::LoggingIn), true) => "logging_in",
            (Some(SessionState::LoggingOff), true) => "logging_off",
            (Some(SessionState::Reconnecting { .. }), true) => "reconnecting",
            _ => "connecting",
        };
    }
}

fn vitals(v: &Vitals) -> CardVitals {
    CardVitals {
        hp: v.hp,
        max_hp: v.max_hp,
        mp: v.mp,
        max_mp: v.max_mp,
        rest: match v.rest {
            Rest::Standing => "standing",
            Rest::Resting => "resting",
            Rest::Meditating => "meditating",
        },
        max_from: None,
    }
}

pub(crate) fn offline_text(off: &Offline) -> String {
    match off {
        Offline::LoggedOff => "logged off".into(),
        Offline::LoginFailed(f) => format!("login failed: {f}"),
        Offline::TakenOver => "taken over by another login".into(),
        Offline::LogoffTimedOut => "the logoff timed out".into(),
        Offline::Dropped => "dropped".into(),
        Offline::SeatLeft => "MudPlay left".into(),
        Offline::HungUp { hp, max_hp } => match max_hp {
            Some(m) => format!("hung up: HP {hp}/{m}"),
            None => format!("hung up: HP {hp}"),
        },
        Offline::SeatLinkLost => "the game closed MudPlay's link".into(),
    }
}

/// Every card, the main character first, then by name.
pub fn ordered(cards: &BTreeMap<String, Card>) -> Vec<Card> {
    let mut out: Vec<Card> = cards.values().cloned().collect();
    out.sort_by_key(|c| !c.main);
    out
}
