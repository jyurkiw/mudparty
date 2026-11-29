//! The mudparty server (design §3.1): it owns the config, hosts the headless bots, and logs.
//!
//! It starts and stops bots by name (one session per character), pushes an edited
//! character file to its running bot, keeps the party view the web page shows (*§6.8*,
//! [`web`]), carries out the page's orders, and on an orderly stop logs every bot off.
//! The hub and the proxy come in later steps.

pub mod check;
pub mod editor;
pub mod findings;
pub mod history;
pub mod map;
mod parties;
pub mod proxy;
pub mod view;
pub mod web;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use history::{History, Position};
use mp_config::Loaded;
use mp_config::{
    CharacterConfig, CircuitRule, Logging, Login, LoginSteps, PartyRole, Place, RoutineRef,
    RuleSpec, Secrets, ServerConfig, character_from_text, load_character, load_routine,
    load_server, parse_duration, revision,
};
use mp_data::places::Places;
use mp_data::{GameData, ShowsAs};
use mp_engine::{
    AllyHp, AutoSwitch, CircuitSettings, CombatSettings, Command, Effect, GearSettings, Inviter,
    LairClocks, LairSettings, LiveConfig, LoginSettings, Offline, PartySettings, Purchase,
    RemoteSettings, Report, RestSettings, RoomBook, RoomInfo, RouteRules, RoutineSettings,
    RuleSettings, ScriptStep, Seat, SessionHandle, SessionSpec, SessionState, SpellFacts, Upstream,
    spawn, spawn_seated,
};
use mp_log::{RollConfig, ServerLog, StreamRolls, SystemClock};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::json;
use tokio::sync::{broadcast, mpsc, watch};
use view::Card;

pub use check::{Checked, check, check_text};
pub use editor::{Choices, EditChecked, EditInput, Opened, Saved};
use findings::Facts;
pub use findings::{Finding, Level};
pub use parties::{BankerView, PartyOrder, PartyView};

/// Waits before each reconnect of a lost link; the last one repeats (design §6.2).
const RECONNECT: [u64; 4] = [5, 10, 30, 60];
/// A combat round on a stock game (design §6.4).
const ROUND: Duration = Duration::from_secs(5);
/// How long a login step waits for the game.
const STEP_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a bot waits on an unanswered `@invite`, or away from its leader, before it
/// checks `par` again (design §6.5).
const PARTY_RETRY: Duration = Duration::from_secs(30);
/// How long after the last sign of poison a bot waits before it tries to rest (design §6.6).
const SICK_WAIT: Duration = Duration::from_secs(30);
/// How long an edited character file must be quiet before it is read.
const SETTLE: Duration = Duration::from_millis(300);
/// How long after a failed walk a routine tries again (#53).
const ROUTINE_RETRY: Duration = Duration::from_secs(30);
/// How long a monster in a lair may stand there unfought before the circuit gives up on it.
const KILL_WAIT: Duration = Duration::from_secs(30);
/// How long a routine reckons a step of a walk takes, moving and confirming the room (#67).
const STEP_TIME: Duration = Duration::from_secs(2);

/// Something a bot did, for anyone watching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotEvent {
    Session {
        name: String,
        report: Report,
    },
    /// The character's file was edited and doesn't read; the bot keeps its old config.
    ConfigError {
        name: String,
        message: String,
    },
}

/// Why a bot didn't start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// The character already has a session.
    Running(String),
    /// Its file is missing or doesn't read.
    Config(String),
    /// Its file has no `login`: the main character, who logs in through MudPlay.
    NoLogin(String),
    /// `secrets.yaml` has no password for this account.
    NoPassword(String),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Running(n) => write!(f, "{n} already has a session"),
            Self::Config(e) => write!(f, "{e}"),
            Self::NoLogin(n) => write!(f, "{n}'s file has no login, so it can't run as a bot"),
            Self::NoPassword(a) => write!(f, "secrets.yaml has no password for account {a}"),
        }
    }
}

impl std::error::Error for StartError {}

/// How many lines of each character's text history are kept.
const TEXT_KEPT: usize = 500;

/// A line of a character's text history (the card's History modal).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TextLine {
    /// Its number, rising across every character: the page asks for those after the last.
    pub seq: u64,
    /// When it came, in milliseconds since 1970.
    pub at: u64,
    /// `chat`, `move`, `combat`, `text` (from the game), `sent` (a line sent to it) or
    /// `event` (the card's own notes: in the game, resting, party).
    pub kind: &'static str,
    pub text: String,
}

/// A routine built on the map (#71): a loop of `waypoints`, a circuit of `lairs` above it
/// when there are any, and a rest above both when `rest` is given; saved as
/// `routines/<name>.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct BuiltRoutine {
    pub name: String,
    pub waypoints: Vec<BuiltWaypoint>,
    #[serde(default)]
    pub lairs: Vec<(u32, u32)>,
    #[serde(default)]
    pub rest: Option<BuiltRest>,
    /// Write over a routine of that name already there.
    #[serde(default)]
    pub overwrite: bool,
}

/// One waypoint of a routine built on the map.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct BuiltWaypoint {
    pub key: (u32, u32),
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default, deserialize_with = "secs")]
    pub delay: Duration,
    #[serde(default)]
    pub no_rest: bool,
}

/// Where a routine built on the map rests, and below what share of HP.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct BuiltRest {
    pub key: (u32, u32),
    pub hp_below: u32,
}

/// A delay from the page, in whole seconds.
fn secs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
    let n = <u64 as serde::Deserialize>::deserialize(d)?;
    Ok(Duration::from_secs(n))
}

/// What the sheet's item actions do (#101).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemAction {
    /// `give <item> to <member>`.
    Give,
    /// `equip <item>`: worn or wielded, as the item is made.
    Equip,
    /// `remove <item>`, for an item worn or held.
    Remove,
    /// `drop <item>`.
    Drop,
    /// Through the party's banker (#100), or `sell <item>` in a shop for a character with
    /// none.
    Sell,
}

/// An order from the web page (design §4.2) for one character.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "order", rename_all = "snake_case")]
pub enum Order {
    /// Start it as a headless bot.
    Start,
    /// Log it off.
    Stop,
    /// `combat`, `nuke` or `rest` on or off, or `all` (every engine) on or off.
    Toggle { switch: String, on: bool },
    /// A line for the game.
    Command { text: String },
    /// Attack this monster first, until it dies.
    Kill { target: String },
    /// Hold it, as a `@wait` from the page.
    Wait,
    /// Free it, as an `@ok` from the page.
    Ok,
    /// Join this leader's party.
    Join { leader: String },
    /// Walk to a room: a key (`1/2141`), or a place from the compiled room files (#63),
    /// keeping out of the rooms in `avoid` (#64); `run`: with combat off for the walk, put
    /// back after (#158).
    Goto {
        room: String,
        #[serde(default)]
        avoid: Vec<String>,
        #[serde(default)]
        run: bool,
    },
    /// Pause movement and automation, the routine with them, as a `@stop`.
    Pause,
    /// Go on after a pause, as a `@rego`.
    Resume,
    /// Read its sheets again (#10): `st` and `i`, once it isn't fighting or resting.
    Refresh,
    /// Give money to another character in the room (#98): `amount` as coins, `25 silver`
    /// or `2 gold 5 silver`, a `give` for each coin named. For a training fee, say: the
    /// banker gives nothing back by itself.
    GiveMoney { to: String, amount: String },
    /// A bank run (#99): for the party's banker, in a bank. Deposits all above the party
    /// file's `banker_keeps`, round after round as the members give, then the bankbook.
    BankRun,
    /// Shopping (#100): for the party's banker, in a shop. Buys each member's wanted gear
    /// the shop sells, cheapest first, and gives it to its owner.
    Shop,
    /// Sell an item carried (#100): the member gives it to its party's banker, in the same
    /// room, who sells it at its own price at the next shop that buys it.
    Sell { item: String },
    /// One of the sheet's item actions (#101): sent through the bot's pacing, then the
    /// sheet read again. `to` is the member a give goes to.
    Item {
        action: ItemAction,
        item: String,
        #[serde(default)]
        to: Option<String>,
    },
    /// Send `line` and give the page its output, under the page's `id` (`help strength`,
    /// `look club`). Played in MudPlay, the line is injected.
    Capture { id: String, line: String },
    /// Take an offline card off Status (#131): the card's ✕ on a bot that went offline by
    /// itself.
    Dismiss,
    /// Read its file again (#94), restarting it on the file if it's running.
    Reload,
}

/// Who a `wait` or `ok` from the web page is from, in `held_by`.
pub const WEB: &str = "web";

impl Bot {
    /// A line for the game from the page: injected into a session played in MudPlay, to wait
    /// for the user's half-typed line and the prompt (design §2); a bot's own, paced.
    fn send_line(&self, line: String) {
        if self.seated {
            self.handle.send(Command::Inject(line));
        } else {
            self.handle.send(Command::Do(Effect::Send(line)));
        }
    }
}

struct Bot {
    handle: SessionHandle,
    rev: String,
    /// Tells this run of the bot from a later one under the same name.
    run: u64,
    /// Driven by a MudPlay seat rather than its engine.
    seated: bool,
    /// The file's `login` it was started with: a change to it needs a new session (#94).
    login: Option<Login>,
}

/// The server's word to a member on its banker (#98): who banks, the keep in copper, and
/// how many more coins the banker can carry.
type BankerWord = (Option<String>, u64, Option<i64>);

/// A banker's visit to a room, and the wants it was sent there (#100).
type ShopVisit = (Option<(u32, u32)>, Vec<Purchase>);

/// A running server.
pub struct Server {
    root: PathBuf,
    config: ServerConfig,
    /// Passwords by account; the page's editor sets them (#110).
    secrets: Mutex<Secrets>,
    bots: Mutex<BTreeMap<String, Bot>>,
    events: broadcast::Sender<BotEvent>,
    log: Mutex<ServerLog>,
    watcher: Mutex<Option<RecommendedWatcher>>,
    /// `gamedata/gamedata.sqlite`, when there is one.
    gamedata: Arc<Mutex<Option<GameData>>>,
    /// The compiled room files in `places/` (#63), for naming rooms; none read is empty.
    /// The compiled room files and the local ones, read again after the map writes one
    /// (#158).
    places: std::sync::RwLock<Arc<Places>>,
    runs: AtomicU64,
    /// Each running character's HP, off its last prompt: passed to the others for their
    /// heals (#126).
    hp: Mutex<BTreeMap<String, AllyHp>>,
    /// The party as the web page shows it, by name.
    cards: Mutex<BTreeMap<String, Card>>,
    /// The party files (#132), as last read from `parties/`.
    parties: Mutex<Vec<PartyView>>,
    /// Held while a party order writes, so two orders don't interleave their writes.
    party_writes: Mutex<()>,
    /// Counts changes to `cards` and `parties`, for the page's feed.
    changed: watch::Sender<u64>,
    /// Each character's text history (the card's History modal), newest last.
    texts: Mutex<HashMap<String, VecDeque<TextLine>>>,
    /// The last text line's number, across characters.
    text_seq: AtomicU64,
    /// `mudparty.sqlite`, when it opens.
    history: Option<Arc<History>>,
    /// The server itself, for what a session asks of it (an invitation by injection).
    me: Mutex<Weak<Server>>,
    /// What each bot was last told of its party's banker (#98), so it's told only changes.
    told_banker: Mutex<BTreeMap<String, BankerWord>>,
    /// Each banker's shop visit (#100): the room, and the wants already sent there, so a
    /// sheet read late doesn't buy one twice.
    shop_asked: Mutex<BTreeMap<String, ShopVisit>>,
    /// Each banker's items to sell at the next shop that buys them (#100).
    to_sell: Mutex<BTreeMap<String, Vec<String>>>,
    /// The map's layouts already made (#69).
    maps: Mutex<map::MapCache>,
}

impl Server {
    /// Starts a server on the data root `root`: reads `mudparty.toml` and `secrets.yaml`,
    /// opens `logs/server.jsonl`, and watches `characters/` and `parties/`. It logs nobody in: the user
    /// does, from the Characters page (#131).
    pub async fn start(root: &Path) -> anyhow::Result<Arc<Self>> {
        let config = load_server(&root.join("mudparty.toml"))?.value;
        let secrets_path = root.join("secrets.yaml");
        let secrets = if secrets_path.exists() {
            Secrets::load(&secrets_path)?
        } else {
            Secrets::default()
        };
        let roll = config.logging.roll_for("server");
        let log = ServerLog::open(
            &root.join("logs"),
            RollConfig {
                file_size: roll.file_size,
                plain_files: roll.plain_files,
                zip_archives: roll.zip_archives,
            },
            Box::new(SystemClock),
        )
        .context("opening logs/server.jsonl")?;
        let characters = root.join("characters");
        std::fs::create_dir_all(&characters)?;
        let parties = root.join("parties");
        std::fs::create_dir_all(&parties)?;
        let (history, history_error) = match History::open(&root.join("mudparty.sqlite")) {
            Ok(h) => (Some(Arc::new(h)), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let places_dir = root.join("places");
        let places = if places_dir.is_dir() {
            Places::load(&places_dir).context("reading places/")?
        } else {
            Places::default()
        };
        let places = std::sync::RwLock::new(Arc::new(places));
        let (events, _) = broadcast::channel(1024);
        let server = Arc::new(Self {
            root: root.to_owned(),
            config,
            secrets: Mutex::new(secrets),
            bots: Mutex::new(BTreeMap::new()),
            events,
            log: Mutex::new(log),
            watcher: Mutex::new(None),
            gamedata: Arc::new(Mutex::new(None)),
            places,
            runs: AtomicU64::new(0),
            hp: Mutex::new(BTreeMap::new()),
            cards: Mutex::new(BTreeMap::new()),
            parties: Mutex::new(Vec::new()),
            party_writes: Mutex::new(()),
            changed: watch::Sender::new(0),
            texts: Mutex::new(HashMap::new()),
            text_seq: AtomicU64::new(0),
            history,
            me: Mutex::new(Weak::new()),
            told_banker: Mutex::new(BTreeMap::new()),
            shop_asked: Mutex::new(BTreeMap::new()),
            to_sell: Mutex::new(BTreeMap::new()),
            maps: Mutex::new(map::MapCache::default()),
        });
        *server.me.lock().expect("me lock") = Arc::downgrade(&server);
        if let Some(e) = history_error {
            server.record("history_open_failed", json!({"error": e}));
        }
        server.record("start", json!({"root": root.display().to_string()}));
        server.open_gamedata();
        server.watch(&characters, &parties)?;
        let mut files: Vec<PathBuf> = std::fs::read_dir(&characters)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        for path in files {
            // Every file gets a card from the start, one that doesn't read saying why (#93).
            server.reload(&path);
            if let Ok(c) = load_character(&path)
                && c.value.autostart
            {
                // No bot logs in by itself any more: the user logs it in from the
                // Characters page (#131, design §17.3). The setting still reads.
                server.record("autostart_ignored", json!({"character": c.value.name}));
            }
        }
        server.refresh_parties();
        Ok(server)
    }

    /// Opens `gamedata/gamedata.sqlite`, importing it first from `silvermere.db` when it is
    /// missing (design §7.5). Without either, bots still log in, but don't fight: the engine
    /// needs the game's monster names to tell monsters from players.
    fn open_gamedata(&self) {
        match open_gamedata(&self.root, &self.config) {
            Ok((gd, imported)) => {
                if let Some(r) = imported {
                    self.record(
                        "gamedata_imported",
                        json!({"rev": r.rev, "rooms": r.rooms, "spells": r.spells, "monsters": r.monsters}),
                    );
                }
                *self.gamedata.lock().expect("gamedata lock") = Some(gd);
            }
            Err(GamedataError::Missing(source)) => self.record(
                "gamedata_missing",
                json!({"silvermere_db": source.display().to_string()}),
            ),
            Err(GamedataError::Import(e)) => {
                self.record("gamedata_import_failed", json!({"error": e}));
            }
            Err(GamedataError::Open(e)) => self.record("gamedata_open_failed", json!({"error": e})),
        }
    }

    /// How a bot fights, from its file and the game data; `None` when its file turns combat
    /// off or there is no game data.
    /// How the bot fights. Built whether or not `automation.combat` starts it on, so
    /// `@auto-combat on` has something to switch on.
    fn combat_for(&self, c: &CharacterConfig) -> Option<CombatSettings> {
        let gd = self.gamedata.lock().expect("gamedata lock");
        let Some(gd) = gd.as_ref() else {
            self.record(
                "combat_off",
                json!({"character": c.name, "why": "no game data"}),
            );
            return None;
        };
        let monsters = gd.monster_names().unwrap_or_default();
        let spells: Vec<_> = c
            .combat
            .tiers
            .iter()
            .map(|t| t.spell.as_str())
            .chain(c.combat.room_tiers.iter().map(|t| t.spell.as_str()))
            .chain(
                c.combat
                    .by_level
                    .iter()
                    .flat_map(|b| b.spells.iter().map(|r| r.cast.as_str())),
            )
            .chain(
                c.combat
                    .by_level
                    .iter()
                    .flat_map(|b| b.heals.iter().map(|h| h.cast.as_str())),
            )
            .filter_map(|short| Some((short.to_owned(), gd.spell_by_short(short).ok()??)))
            .collect();
        let spell_costs = spells
            .iter()
            .map(|(short, s)| (short.clone(), s.mana as i32))
            .collect();
        // What the engine needs to tell a room spell and count its casts (#125).
        let spell_facts = spells
            .into_iter()
            .map(|(short, s)| {
                let (room, party) = (s.hits_room(), s.hits_party());
                let facts = SpellFacts {
                    name: s.name,
                    room,
                    party,
                    cast_line: s.cast_line,
                };
                (short, facts)
            })
            .collect();
        let routine = match &c.routine {
            Some(RoutineRef::Named { name, .. }) => Some(name.clone()),
            Some(RoutineRef::Inline(r)) => Some(r.name.clone()),
            None => None,
        };
        Some(CombatSettings {
            name: c.name.clone(),
            leader: c.party.leader.clone(),
            targeting: c.combat.targeting.clone(),
            tiers: c.combat.tiers.clone(),
            room_tiers: c.combat.room_tiers.clone(),
            melee: c.combat.melee.clone(),
            spell_costs,
            monsters,
            // The rooms' keepers, from the compiled room files: never a glob's target (#89).
            keepers: self.places().keepers(),
            leader_target_stale: self.config.stale.target,
            round: ROUND,
            by_level: c.combat.by_level.clone(),
            spell_facts,
            routine,
            flee_below: c.combat.flee_below,
        })
    }

    /// Where the web page is served (`listen.client_hub`).
    pub fn listen(&self) -> SocketAddr {
        self.config.listen.client_hub
    }

    /// Where MudPlay connects (`listen.proxy`).
    pub fn proxy_listen(&self) -> SocketAddr {
        self.config.listen.proxy
    }

    /// Where `name` was last known to be, from `mudparty.sqlite`.
    pub fn last_position(&self, name: &str) -> Option<Position> {
        self.history.as_ref()?.last(name)
    }

    /// Records where `name` is now, from its card, and why.
    fn note_position(&self, name: &str, why: String) {
        let card = self.cards.lock().expect("cards lock").get(name).cloned();
        let Some(card) = card else { return };
        let Some(room) = card.room else {
            self.record("position_unknown", json!({"character": name, "why": why}));
            return;
        };
        let p = Position {
            map: room.map,
            room: room.room,
            room_name: room.name,
            hp: card.vitals.map(|v| v.hp),
            max_hp: card.vitals.and_then(|v| v.max_hp),
            why,
            at: jiff::Timestamp::now().to_string(),
        };
        self.record("position", json!({"character": name, "position": p}));
        if let Some(h) = &self.history
            && let Err(e) = h.record(name, &p)
        {
            self.record("history_write_failed", json!({"error": e.to_string()}));
        }
        self.card(name, |c| c.last_position = Some(p));
    }

    /// Every character's card, the main character first.
    pub fn party(&self) -> Vec<Card> {
        view::ordered(&self.cards.lock().expect("cards lock"))
    }

    /// Changes whenever a card does.
    pub fn watch_party(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Changes `name`'s card, if it has one.
    /// Adds lines to a character's text history, keeping the last [`TEXT_KEPT`].
    fn add_text(&self, name: &str, lines: impl IntoIterator<Item = (&'static str, String)>) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let mut texts = self.texts.lock().expect("texts lock");
        let list = texts.entry(name.to_owned()).or_default();
        for (kind, text) in lines {
            let seq = self.text_seq.fetch_add(1, Ordering::Relaxed) + 1;
            list.push_back(TextLine {
                seq,
                at,
                kind,
                text,
            });
            if list.len() > TEXT_KEPT {
                list.pop_front();
            }
        }
    }

    /// A character's text history after line `since` (0 for all that's kept), oldest first.
    pub fn texts(&self, name: &str, since: u64) -> Vec<TextLine> {
        self.texts
            .lock()
            .expect("texts lock")
            .get(name)
            .map(|l| l.iter().filter(|t| t.seq > since).cloned().collect())
            .unwrap_or_default()
    }

    fn card(&self, name: &str, f: impl FnOnce(&mut Card)) {
        let mut cards = self.cards.lock().expect("cards lock");
        if let Some(c) = cards.get_mut(name) {
            f(c);
            drop(cards);
            self.changed.send_modify(|n| *n += 1);
        }
    }

    /// Makes or refreshes the card for a character file, with its traps (#93), which are
    /// logged too.
    fn card_for(&self, c: &CharacterConfig) {
        let main = self.config.main_character.as_deref() == Some(c.name.as_str());
        let last = self.last_position(&c.name);
        let password_set = c.login.as_ref().is_some_and(|l| {
            self.secrets
                .lock()
                .expect("secrets lock")
                .password(&l.account)
                .is_some()
        });
        let found = self.findings_for(c);
        if !found.is_empty() {
            self.record("findings", json!({"character": c.name, "findings": found}));
        }
        self.cards
            .lock()
            .expect("cards lock")
            .entry(c.name.clone())
            .and_modify(|card| {
                card.configure(c, password_set);
                card.findings = found.clone();
            })
            .or_insert_with(|| {
                let mut card = Card::new(c, main);
                card.configure(c, password_set);
                card.findings = found.clone();
                card.last_position = last;
                // The sheet as last read, kept in mudparty.sqlite (#10).
                for part in self.history.iter().flat_map(|h| h.sheets(&c.name)) {
                    card.report(&Report::Sheet(part), |_, _| None);
                }
                card
            });
        self.changed.send_modify(|n| *n += 1);
    }

    /// A character file's traps (#93), against the secrets, the game data and its routine.
    fn findings_for(&self, c: &CharacterConfig) -> Vec<Finding> {
        let routine = c
            .routine
            .as_ref()
            .and_then(|rr| load_routine(&self.root.join("routines"), &c.name, rr).ok());
        let secrets = self.secrets.lock().expect("secrets lock").clone();
        let gd = self.gamedata.lock().expect("gamedata lock");
        let facts = Facts {
            secrets: &secrets,
            gd: gd.as_ref(),
            main_character: self.config.main_character.as_deref(),
            routine: routine.as_ref(),
            keepers_known: !self.places().keepers().is_empty(),
        };
        findings::character(c, &format!("characters/{}.yaml", c.name), &facts)
    }

    /// `text` with the data root's path taken out of the file names in it, so a card says
    /// `characters/Grond.yaml` rather than the whole path.
    fn root_relative(&self, text: &str) -> String {
        let root = self.root.display().to_string();
        let mut out = text.to_owned();
        for r in [
            root.clone(),
            root.replace('\\', "/"),
            root.replace('/', "\\"),
        ] {
            for sep in ['/', '\\'] {
                out = out.replace(&format!("{r}{sep}"), "");
            }
        }
        out.replace("characters\\", "characters/")
    }

    /// The card for a file that doesn't read, or isn't read, says why: made from the file's
    /// name when there's no card yet (#93).
    fn card_unread(&self, name: &str, why: String) {
        let main = self.config.main_character.as_deref() == Some(name);
        self.cards
            .lock()
            .expect("cards lock")
            .entry(name.to_owned())
            .and_modify(|card| card.config_error = Some(why.clone()))
            .or_insert_with(|| Card::unread(name, main, why.clone()));
        self.changed.send_modify(|n| *n += 1);
    }

    /// Carries out an order from the web page. `Ok` says what was done; `Err` why not.
    pub fn order(self: &Arc<Self>, name: &str, order: Order) -> Result<String, String> {
        if !self.cards.lock().expect("cards lock").contains_key(name) {
            return Err(format!("no character {name}"));
        }
        self.record(
            "order",
            json!({"character": name, "order": format!("{order:?}")}),
        );
        let cmd = match order {
            Order::Reload => return self.reload_order(name),
            Order::Dismiss => {
                let mut cards = self.cards.lock().expect("cards lock");
                let card = cards.get_mut(name).expect("a card, checked above");
                card.dismiss()?;
                drop(cards);
                self.changed.send_modify(|n| *n += 1);
                return Ok(format!("{name} dismissed"));
            }
            Order::Start => {
                return self
                    .start_bot(name)
                    .map(|()| format!("{name} starting"))
                    .map_err(|e| e.to_string());
            }
            Order::Stop => {
                if !self.running().iter().any(|n| n == name) {
                    return Err(format!("{name} isn't running"));
                }
                if self.seated(name) {
                    return Err(format!("{name} is played in MudPlay"));
                }
                let me = Arc::clone(self);
                let who = name.to_owned();
                tokio::spawn(async move { me.stop_bot(&who).await });
                return Ok(format!("{name} logging off"));
            }
            Order::Toggle { switch, on } => Command::Do(match switch.as_str() {
                "combat" => Effect::SetAuto(AutoSwitch::Combat, on),
                "nuke" => Effect::SetAuto(AutoSwitch::Nuke, on),
                "rest" => Effect::SetAuto(AutoSwitch::Rest, on),
                "all" => Effect::AllOff(!on),
                other => return Err(format!("no switch {other:?}")),
            }),
            Order::Command { text } if text.trim().is_empty() => {
                return Err("an empty command".into());
            }
            Order::Command { text } if self.seated(name) => return self.inject(name, &text),
            Order::Command { text } => Command::Do(Effect::Send(text)),
            Order::Kill { target } => Command::Kill { target },
            Order::Wait => Command::Do(Effect::Wait(WEB.into())),
            Order::Ok => Command::Do(Effect::Ok(WEB.into())),
            Order::Join { leader } => Command::Do(Effect::Join(leader)),
            Order::Pause => Command::Do(Effect::Stop(true)),
            Order::Resume => Command::Do(Effect::Stop(false)),
            // Played in MudPlay, Refresh types the sheet's commands into the session (#10).
            Order::Refresh if self.seated(name) => {
                for line in ["st", "i", "spells"] {
                    self.inject(name, line)?;
                }
                return Ok(format!("queued st, i and spells for {name}"));
            }
            Order::Refresh => Command::RefreshSheet,
            Order::BankRun => {
                let Some(keeps) = self.banker_keeps(name) else {
                    return Err(format!("{name} isn't its party's banker"));
                };
                self.record("bank_run", json!({"character": name, "by": "order"}));
                Command::BankRun { keeps }
            }
            Order::Sell { item } => return self.sell(name, &item),
            Order::Item { action, item, to } => return self.item_action(name, action, &item, to),
            Order::Shop => {
                if self.banker_keeps(name).is_none() {
                    return Err(format!("{name} isn't its party's banker"));
                }
                let wants = self.wants_here(name);
                if wants.is_empty() {
                    return Ok(format!("{name}: nothing wanted is sold here"));
                }
                self.record("shop", json!({"character": name, "by": "order"}));
                Command::Shop { wants }
            }
            Order::GiveMoney { to, amount } => {
                let lines = give_lines(&to, &amount)?;
                let bots = self.bots.lock().expect("bots lock");
                let Some(b) = bots.get(name) else {
                    return Err(format!("{name} isn't running"));
                };
                for line in &lines {
                    b.send_line(line.clone());
                }
                drop(bots);
                self.record(
                    "give_money",
                    json!({"character": name, "to": to, "amount": amount}),
                );
                return Ok(format!("{name} gives {to} {}", amount.trim()));
            }
            Order::Capture { line, .. } if line.trim().is_empty() => {
                return Err("an empty command".into());
            }
            Order::Capture { id, line } => Command::Capture { id, line },
            Order::Goto { room, avoid, run } => Command::Goto {
                run,
                to: place(&self.places(), &Place::Named(room), None)?,
                rules: route_rules(
                    &self.places(),
                    None,
                    &avoid.into_iter().map(Place::Named).collect::<Vec<_>>(),
                    &[],
                    &[],
                    &BTreeMap::new(),
                )?,
            },
        };
        let bots = self.bots.lock().expect("bots lock");
        let Some(bot) = bots.get(name) else {
            return Err(format!("{name} isn't running"));
        };
        // A seated session injects a capture's line itself; nothing else goes to it.
        if bot.seated && !matches!(cmd, Command::Capture { .. }) {
            return Err(format!("{name} is played in MudPlay"));
        }
        bot.handle.send(cmd);
        Ok("sent".into())
    }

    /// The room files as last read.
    fn places(&self) -> Arc<Places> {
        Arc::clone(&self.places.read().expect("places lock"))
    }

    /// Changes the local places file of `key`'s area with `change` (#158), reads the room
    /// files again, and keeps the change only if they still read; returns what `change` said.
    fn edit_local<T>(
        &self,
        key: (u32, u32),
        change: impl FnOnce(&str, &str, &str) -> Result<(String, T), String>,
    ) -> Result<T, String> {
        let places = self.places();
        let facts = places.facts(key).ok_or_else(|| {
            format!(
                "{}/{} isn't in a compiled area: run places compile",
                key.0, key.1
            )
        })?;
        let dir = self.root.join("places");
        let path = dir.join(format!("{}.local.yaml", facts.area));
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        let (after, said) = change(&before, &facts.area, &facts.slug)?;
        std::fs::write(&path, &after).map_err(|e| format!("{}: {e}", path.display()))?;
        match Places::load(&dir) {
            Ok(fresh) => {
                *self.places.write().expect("places lock") = Arc::new(fresh);
                self.maps.lock().expect("maps lock").clear();
                Ok(said)
            }
            Err(e) => {
                // Put the file back as it was: the change didn't read.
                let _ = std::fs::write(&path, &before);
                Err(e.to_string())
            }
        }
    }

    /// The rooms a walk from `from` to `to` would go through, the destination last, keeping
    /// out of the local files' avoided rooms (#158): the map's preview. An error says what
    /// stands in the way.
    pub fn route_preview(
        &self,
        from: (u32, u32),
        to: (u32, u32),
    ) -> Result<Vec<(u32, u32)>, String> {
        let places = self.places();
        let rules = mp_data::RouteRules {
            avoid_rooms: places
                .avoided()
                .iter()
                .map(|k| (i64::from(k.0), i64::from(k.1)))
                .collect(),
            ..Default::default()
        };
        let gd = self.gamedata.lock().expect("gamedata lock");
        let gd = gd.as_ref().ok_or("no game data to plan a walk on")?;
        let steps = gd
            .route_with(
                (from.0.into(), from.1.into()),
                (to.0.into(), to.1.into()),
                &rules,
            )
            .map_err(|e| e.to_string())?;
        Ok(steps
            .into_iter()
            .filter_map(|s| {
                Some((
                    u32::try_from(s.to_map).ok()?,
                    u32::try_from(s.to_room).ok()?,
                ))
            })
            .collect())
    }

    /// The local files' named places (#158): `(area, name, key)`.
    pub fn saved_places(&self) -> Vec<(String, String, (u32, u32))> {
        self.places().alias_list()
    }

    /// A room as a routine names it: `area:slug` from the compiled room files, so it can't be
    /// ambiguous; its key when no compiled area has it.
    fn place_name(&self, key: (u32, u32)) -> String {
        self.places().facts(key).map_or_else(
            || format!("{}/{}", key.0, key.1),
            |f| format!("{}:{}", f.area, f.slug),
        )
    }

    /// Saves a routine built on the map (#71) as `routines/<name>.yaml`: a rest, a circuit
    /// and a loop, as given. The file must read as a routine, or nothing is kept; one of that
    /// name already there is written over only when asked.
    pub fn save_routine(&self, b: &BuiltRoutine) -> Result<String, String> {
        let name = b.name.trim();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "{name:?} isn't a name: letters, digits, - and _ only"
            ));
        }
        if b.waypoints.is_empty() {
            return Err("a loop needs at least one waypoint".into());
        }
        let places = self.places();
        let mut out = format!(
            "# Built on the map (#71). Edit it by hand as you like; the map writes it whole.
schema: 1
name: {name}
do:
"
        );
        if let Some(r) = &b.rest {
            if !(1..=100).contains(&r.hp_below) {
                return Err("rest below: a share of HP from 1% to 100%".into());
            }
            out.push_str(&format!(
                "  - rest:
      at: {}
      when: {{ hp_below: {}% }}
",
                self.place_name(r.key),
                r.hp_below
            ));
        }
        if !b.lairs.is_empty() {
            for k in &b.lairs {
                let respawn = places.lair_respawn(*k);
                if respawn.is_none_or(|t| mp_config::parse_duration(t).is_err()) {
                    return Err(format!(
                        "{} isn't a lair whose respawn the room files know",
                        self.place_name(*k)
                    ));
                }
            }
            let lairs: Vec<String> = b.lairs.iter().map(|k| self.place_name(*k)).collect();
            out.push_str(&format!(
                "  - circuit:
      lairs: [{}]
",
                lairs.join(", ")
            ));
        }
        out.push_str(
            "  - loop:
",
        );
        for w in &b.waypoints {
            let at = self.place_name(w.key);
            let mut extra = Vec::new();
            if let Some(c) = w
                .command
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
            {
                // A JSON string is a YAML string, quotes and all.
                extra.push(format!(
                    "command: {}",
                    serde_json::to_string(c).unwrap_or_default()
                ));
            }
            if !w.delay.is_zero() {
                extra.push(format!("delay: {}", mp_config::format_duration(w.delay)));
            }
            if w.no_rest {
                extra.push("no_rest: true".into());
            }
            if extra.is_empty() {
                out.push_str(&format!(
                    "      - {at}
"
                ));
            } else {
                out.push_str(&format!(
                    "      - {{ at: {at}, {} }}
",
                    extra.join(", ")
                ));
            }
        }
        let dir = self.root.join("routines");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(format!("{name}.yaml"));
        let before = std::fs::read_to_string(&path).ok();
        if before.is_some() && !b.overwrite {
            return Err(format!("routines/{name}.yaml already exists"));
        }
        std::fs::write(&path, &out).map_err(|e| format!("{}: {e}", path.display()))?;
        // It must read as a routine: a character naming it would.
        let r#ref = mp_config::RoutineRef::Named {
            name: name.to_owned(),
            with: Default::default(),
        };
        if let Err(e) = load_routine(&dir, "map", &r#ref) {
            match &before {
                Some(old) => {
                    let _ = std::fs::write(&path, old);
                }
                None => {
                    let _ = std::fs::remove_file(&path);
                }
            }
            return Err(e.to_string());
        }
        self.record(
            "routine_saved",
            json!({"routine": name, "waypoints": b.waypoints.len(), "lairs": b.lairs.len()}),
        );
        Ok(format!(
            "saved routines/{name}.yaml: name it as a character's routine to run it"
        ))
    }

    /// *Save as Go To* (#158): the room `key` named `name` in its area's local places file,
    /// for walks and routines to use.
    pub fn save_place(&self, name: &str, key: (u32, u32)) -> Result<String, String> {
        let said = self.edit_local(key, |text, area, slug| {
            let out = mp_data::places::add_alias(text, area, name, slug)?;
            Ok((out, format!("{name} is {area}:{slug}")))
        })?;
        self.record(
            "place_saved",
            json!({"name": name, "room": format!("{}/{}", key.0, key.1)}),
        );
        Ok(said)
    }

    /// *Avoid this room* (#158): `key` added to its area's local `avoid:`, or taken off;
    /// whether it's avoided now. Every walk keeps out of it.
    pub fn toggle_avoid(&self, key: (u32, u32)) -> Result<bool, String> {
        let on = self.edit_local(key, |text, area, slug| {
            mp_data::places::toggle_avoid(text, area, slug)
        })?;
        self.record(
            "room_avoided",
            json!({"room": format!("{}/{}", key.0, key.1), "avoided": on}),
        );
        Ok(on)
    }

    /// The map around `from` (#69, design §18.2), `radius` steps out (at most
    /// [`map::MOST`]); none without game data.
    pub fn map(&self, from: (u32, u32), radius: u32) -> Option<Arc<map::MapView>> {
        let radius = radius.clamp(1, map::MOST);
        if let Some(v) = self.maps.lock().expect("maps lock").get((from, radius)) {
            return Some(v);
        }
        let view = {
            let gd = self.gamedata.lock().expect("gamedata lock");
            Arc::new(map::build(gd.as_ref()?, &self.places(), from, radius))
        };
        self.maps
            .lock()
            .expect("maps lock")
            .put((from, radius), Arc::clone(&view));
        Some(view)
    }

    /// Rooms matching `text` (#157): a key finds its room, anything else rooms with it in
    /// their names; none without game data.
    pub fn find_rooms(&self, text: &str, limit: usize) -> Vec<map::RoomHit> {
        let gd = self.gamedata.lock().expect("gamedata lock");
        gd.as_ref()
            .map(|gd| map::find(gd, &self.places(), text, limit))
            .unwrap_or_default()
    }

    /// What the map draws over its layout (#70): every lair's clock, and each running bot's
    /// circuit, camp, rest and avoided rooms.
    pub fn overlays(&self) -> map::Overlays {
        let names: Vec<String> = self
            .bots
            .lock()
            .expect("bots lock")
            .iter()
            .filter(|(_, b)| !b.seated)
            .map(|(n, _)| n.clone())
            .collect();
        let mut respawns: BTreeMap<(u32, u32), Duration> = BTreeMap::new();
        let mut characters = Vec::new();
        for name in names {
            let Ok(c) = load_character(&self.file(&name)) else {
                continue;
            };
            let Ok(Some(rs)) = self.routine_for(&c.value) else {
                continue;
            };
            let mut plan = map::Plan {
                name,
                circuit: Vec::new(),
                waypoints: Vec::new(),
                camp: None,
                rest: None,
                avoid: rs.route.avoid_rooms.iter().copied().collect(),
            };
            for rule in &rs.rules {
                match rule {
                    mp_engine::RuleSettings::Circuit(cs) => {
                        for l in &cs.lairs {
                            plan.circuit.push(l.at);
                            respawns.insert(l.at, l.respawn);
                        }
                    }
                    mp_engine::RuleSettings::Camp { at, .. } => {
                        plan.camp.get_or_insert(*at);
                    }
                    mp_engine::RuleSettings::Loop(l) => {
                        plan.waypoints.extend(l.waypoints.iter().map(|w| w.at));
                    }
                    mp_engine::RuleSettings::Rest { at, .. } => {
                        plan.rest.get_or_insert(*at);
                    }
                    _ => {}
                }
            }
            characters.push(plan);
        }
        let now = SystemTime::now();
        let lairs = self
            .history
            .iter()
            .flat_map(|h| h.lair_clears())
            .map(|(key, cleared)| {
                let respawn = respawns.get(&key).copied().or_else(|| {
                    self.places()
                        .lair_respawn(key)
                        .and_then(|t| mp_config::parse_duration(t).ok())
                });
                let ready_in_secs = respawn.map(|r| {
                    (cleared + r)
                        .duration_since(now)
                        .map_or(0, |left| left.as_secs())
                });
                map::LairClock {
                    key,
                    respawn_secs: respawn.map(|r| r.as_secs()),
                    ready_in_secs,
                }
            })
            .collect();
        map::Overlays {
            lairs,
            characters,
            avoided: self.places().avoided().iter().copied().collect(),
        }
    }

    /// What the room details panel shows of a room (#157).
    pub fn room_details(&self, key: (u32, u32)) -> Option<map::RoomDetails> {
        let gd = self.gamedata.lock().expect("gamedata lock");
        map::details(gd.as_ref()?, &self.places(), key)
    }

    /// Everything bots do, from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<BotEvent> {
        self.events.subscribe()
    }

    /// The characters with a session, by name.
    pub fn running(&self) -> Vec<String> {
        self.bots
            .lock()
            .expect("bots lock")
            .keys()
            .cloned()
            .collect()
    }

    // The server log is never allowed to stop the server, so a failed write is dropped.
    fn record(&self, kind: &str, fields: serde_json::Value) {
        let _ = self.log.lock().expect("log lock").record(kind, fields);
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join("characters").join(format!("{name}.yaml"))
    }

    /// Starts `name` as a headless bot.
    pub fn start_bot(self: &Arc<Self>, name: &str) -> Result<(), StartError> {
        let mut bots = self.bots.lock().expect("bots lock");
        if bots.contains_key(name) {
            return Err(StartError::Running(name.to_owned()));
        }
        let loaded =
            load_character(&self.file(name)).map_err(|e| StartError::Config(e.to_string()))?;
        let c = loaded.value;
        // The routine's places and avoid lists name rooms in the compiled room files.
        self.routine_for(&c).map_err(StartError::Config)?;
        let login = self.login_for(&c)?;
        let spec = self.spec_for(&c, &loaded.rev, login);
        let (tx, rx) = mpsc::unbounded_channel();
        let handle = spawn(spec, tx);
        self.attach(&mut bots, &c, loaded.rev, handle, rx, false);
        drop(bots);
        self.record("bot_start", json!({"character": name}));
        Ok(())
    }

    /// How `c` logs in: its file's login, with its account's password from secrets.yaml.
    /// Reads `secrets.yaml` again (#94), so a password written into it by hand is used at
    /// the next login with no restart of the server. One that doesn't read leaves the
    /// passwords as they were, and is logged.
    fn refresh_secrets(&self) {
        let path = self.root.join("secrets.yaml");
        let fresh = if path.exists() {
            match Secrets::load(&path) {
                Ok(s) => s,
                Err(e) => {
                    self.record("secrets_unreadable", json!({"error": e.to_string()}));
                    return;
                }
            }
        } else {
            Secrets::default()
        };
        *self.secrets.lock().expect("secrets lock") = fresh;
    }

    fn login_for(&self, c: &CharacterConfig) -> Result<LoginSettings, StartError> {
        self.refresh_secrets();
        let login = c
            .login
            .clone()
            .ok_or_else(|| StartError::NoLogin(c.name.clone()))?;
        let password = self
            .secrets
            .lock()
            .expect("secrets lock")
            .password(&login.account)
            .map(str::to_owned)
            .ok_or_else(|| StartError::NoPassword(login.account.clone()))?;
        Ok(LoginSettings {
            account: login.account.clone(),
            password,
            takeover: login.takeover,
            step_timeout: STEP_TIMEOUT,
            // Steps written in the character's file (#33), or silvermere's dialogue.
            script: match &login.steps {
                LoginSteps::DefaultSilvermere => None,
                LoginSteps::Steps(steps) => Some(
                    steps
                        .iter()
                        .map(|s| ScriptStep {
                            wait: s.wait.clone(),
                            send: s.send.clone(),
                        })
                        .collect(),
                ),
            },
        })
    }

    /// Reads `name`'s file again, from its card (#94). The file is checked as `check` does,
    /// and a running bot is restarted on it: it logs off and on, and re-joins a party only
    /// if its leader is still in the room. Anything wrong refuses the reload, and a running
    /// bot runs on as it was: a file that doesn't read or has a problem, a character played
    /// in MudPlay, or a bot that couldn't log in again.
    fn reload_order(self: &Arc<Self>, name: &str) -> Result<String, String> {
        let refused = |why: String| format!("not reloaded: {why}");
        let path = self.file(name);
        let text = std::fs::read_to_string(&path).map_err(|_| format!("{name} has no file"))?;
        let checked =
            check_text(&self.root, &path, &text, None).map_err(|e| refused(e.to_string()))?;
        if !checked.problems.is_empty() {
            return Err(refused(checked.problems.join("; ")));
        }
        let c = character_from_text(&path, &text).map_err(|e| refused(e.to_string()))?;
        let seated = self
            .bots
            .lock()
            .expect("bots lock")
            .get(name)
            .map(|b| b.seated);
        if seated == Some(true) {
            return Err(refused(format!("{name} is played in MudPlay")));
        }
        let running = seated.is_some();
        let login = if running {
            self.routine_for(&c).map_err(refused)?;
            Some(self.login_for(&c).map_err(|e| refused(e.to_string()))?)
        } else {
            None
        };
        self.card_for(&c);
        // Only a changed login needs a new session; the rest a running bot takes as it
        // runs (#94).
        let same_login = self
            .bots
            .lock()
            .expect("bots lock")
            .get(name)
            .is_some_and(|b| b.login == c.login);
        let restart = running && !same_login;
        self.record(
            "reload",
            json!({"character": name, "restart": restart, "live": running && !restart}),
        );
        if !running {
            return Ok(format!("{name}'s file reloaded"));
        }
        if let (false, Some(login)) = (restart, login) {
            let rev = revision(text.as_bytes());
            let spec = self.spec_for(&c, &rev, login);
            let live = LiveConfig {
                rev: rev.clone(),
                statline: spec.statline,
                combat: spec.combat,
                rest: spec.rest,
                remote: spec.remote,
                party: spec.party,
                routine: spec.routine,
                automation: spec.automation,
            };
            let mut bots = self.bots.lock().expect("bots lock");
            let Some(bot) = bots.get_mut(name) else {
                return Err(refused(format!("{name} stopped running")));
            };
            bot.rev = rev;
            bot.handle.send(Command::Apply(Box::new(live)));
            return Ok(format!(
                "{name} takes its file without logging off, once it's out of any fight, walk or rest"
            ));
        }
        let me = Arc::clone(self);
        let who = name.to_owned();
        tokio::spawn(async move {
            me.stop_bot(&who).await;
            if let Err(e) = me.start_bot(&who) {
                let message = format!("not restarted after its reload: {e}");
                me.record("reload_failed", json!({"character": who, "error": message}));
                me.card(&who, |c| c.config_error = Some(message.clone()));
                let _ = me.events.send(BotEvent::ConfigError { name: who, message });
            }
        });
        Ok(format!("{name} restarting on its file"))
    }

    /// Sends `text` as a seated character (design §2): it waits until the user has no
    /// half-typed line in MudPlay and the last line's prompt is back.
    pub fn inject(&self, name: &str, text: &str) -> Result<String, String> {
        if text.trim().is_empty() {
            return Err("an empty command".into());
        }
        let bots = self.bots.lock().expect("bots lock");
        match bots.get(name) {
            Some(b) if b.seated => {
                b.handle.send(Command::Inject(text.to_owned()));
                drop(bots);
                self.record("inject", json!({"character": name, "line": text}));
                Ok(format!("queued for {name}"))
            }
            _ => Err(format!("{name} isn't being played in MudPlay")),
        }
    }

    /// Whether `name`'s session is driven by a MudPlay seat and in the game.
    pub(crate) fn seat_in_game(&self, name: &str) -> bool {
        self.seated(name)
            && self
                .cards
                .lock()
                .expect("cards lock")
                .get(name)
                .is_some_and(|c| {
                    matches!(
                        c.mode,
                        "idle" | "fighting" | "resting" | "meditating" | "waiting"
                    )
                })
    }

    /// `#who`'s answer: each character mudparty holds, and who drives it.
    pub(crate) fn who(&self) -> String {
        let bots = self.bots.lock().expect("bots lock");
        let list: Vec<String> = bots
            .iter()
            .map(|(n, b)| format!("{n} ({})", if b.seated { "MudPlay" } else { "bot" }))
            .collect();
        if list.is_empty() {
            "no characters".into()
        } else {
            list.join(", ")
        }
    }

    /// Whether `name`'s session is driven by a MudPlay seat.
    fn seated(&self, name: &str) -> bool {
        self.bots
            .lock()
            .expect("bots lock")
            .get(name)
            .is_some_and(|b| b.seated)
    }

    /// The game's `host:port`.
    pub fn game(&self) -> String {
        format!("{}:{}", self.config.game.host, self.config.game.port)
    }

    /// Whose session a MudPlay seat is, from the account it typed (design §2.1): the
    /// character whose `login.account` it is, else `main_character`, else a character named
    /// as typed with no file.
    fn seat_character(&self, account: &str) -> (String, Option<Loaded<CharacterConfig>>) {
        let dir = self.root.join("characters");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
            .unwrap_or_default();
        files.sort();
        for p in files
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "yaml"))
        {
            if let Ok(l) = load_character(p)
                && l.value
                    .login
                    .as_ref()
                    .is_some_and(|g| g.account.eq_ignore_ascii_case(account))
            {
                return (l.value.name.clone(), Some(l));
            }
        }
        match &self.config.main_character {
            Some(main) => (main.clone(), load_character(&self.file(main)).ok()),
            None => (account.to_owned(), None),
        }
    }

    /// Attaches a MudPlay seat to a new session on `upstream`, named from the account
    /// MudPlay typed (design §2.1). A bot already playing that character is left to the
    /// game's takeover question, which MudPlay answers. Returns the session's name.
    pub fn seat_session(self: &Arc<Self>, account: &str, upstream: Upstream, seat: Seat) -> String {
        let (name, loaded) = self.seat_character(account);
        let c = match &loaded {
            Some(l) => l.value.clone(),
            None => match CharacterConfig::from_yaml(&format!("schema: 1\nname: {name:?}\n")) {
                Ok(c) => c,
                Err(_) => CharacterConfig::from_yaml("schema: 1\nname: Unknown\n")
                    .expect("a literal file"),
            },
        };
        let rev = loaded.map(|l| l.rev).unwrap_or_default();
        let login = LoginSettings {
            account: account.to_owned(),
            password: self
                .secrets
                .lock()
                .expect("secrets lock")
                .password(account)
                .unwrap_or_default()
                .to_owned(),
            takeover: true,
            step_timeout: STEP_TIMEOUT,
            script: None,
        };
        let spec = self.spec_for(&c, &rev, login);
        let (tx, rx) = mpsc::unbounded_channel();
        let handle = spawn_seated(spec, upstream, seat, tx);
        let mut bots = self.bots.lock().expect("bots lock");
        if let Some(old) = bots.remove(&name) {
            // The game takes the character over from the old session; let it finish.
            self.record("seat_takes_over", json!({"character": name}));
            tokio::spawn(old.handle.finished());
        }
        self.attach(&mut bots, &c, rev, handle, rx, true);
        drop(bots);
        self.record(
            "seat_attached",
            json!({"character": name, "account": account}),
        );
        name
    }

    /// What a session for `c` runs on.
    fn spec_for(&self, c: &CharacterConfig, rev: &str, login: LoginSettings) -> SessionSpec {
        // A member of a party file follows its leader (#132), and its card says whom (#133).
        let c = &self.with_party(c);
        let party = party_for(c);
        let leader = party.as_ref().map(|p| p.leader.clone());
        self.card(&c.name, |card| card.session_leader = leader);
        SessionSpec {
            name: c.name.clone(),
            game: self.game(),
            login,
            statline: c.statline.clone(),
            config_rev: rev.to_owned(),
            logoff_timeout: self.config.logoff_timeout,
            reconnect_delays: RECONNECT.iter().map(|s| Duration::from_secs(*s)).collect(),
            logs: Some(self.root.join("logs")),
            log_rolls: log_rolls(&self.config.logging),
            combat: self.combat_for(c),
            pacing: Default::default(),
            party,
            rest: rest_for(c),
            remote: Some(RemoteSettings {
                name: c.name.clone(),
                allow: c.remote.allow.clone(),
                channels: c.remote.channels.clone(),
                warn_denied: c.remote.warn_denied,
                version: env!("CARGO_PKG_VERSION").to_owned(),
            }),
            automation: c.automation,
            rooms: Some(Arc::new(GameRooms(Arc::clone(&self.gamedata)))),
            hang_up_below: c.unattended.hang_up_below,
            statline_store: self
                .history
                .clone()
                .map(|h| h as Arc<dyn mp_engine::StatlineStore>),
            statline_restore: c.statline_restore,
            // A seated session runs no routine, so a routine that doesn't read is no matter
            // there; a bot's is checked before it starts.
            routine: self.routine_for(c).unwrap_or(None),
            inviter: c.party.invite_by_injection.then(|| {
                Arc::new(SeatInviter(self.me.lock().expect("me lock").clone())) as Arc<dyn Inviter>
            }),
        }
    }

    /// Puts a new session in the running list and its card, and follows its reports.
    fn attach(
        self: &Arc<Self>,
        bots: &mut BTreeMap<String, Bot>,
        c: &CharacterConfig,
        rev: String,
        handle: SessionHandle,
        mut rx: mpsc::UnboundedReceiver<Report>,
        seated: bool,
    ) {
        let name = c.name.clone();
        let automation = c.automation;
        self.card_for(c);
        self.card(&name, |card| card.started(automation, seated));
        let run = self.runs.fetch_add(1, Ordering::Relaxed);
        self.told_banker.lock().expect("told lock").remove(&name);
        bots.insert(
            name.clone(),
            Bot {
                handle,
                rev,
                run,
                seated,
                login: c.login.clone(),
            },
        );
        // What the others' prompts last said, for its heals (#126).
        if let Some(b) = bots.get(&name) {
            for (other, hp) in self.hp.lock().expect("hp lock").iter() {
                if *other != name {
                    b.handle.send(Command::Ally {
                        name: other.clone(),
                        hp: Some(*hp),
                    });
                }
            }
        }
        let me = Arc::clone(self);
        let who = name;
        tokio::spawn(async move {
            while let Some(report) = rx.recv().await {
                match &report {
                    Report::Vitals(v) => me.share_hp(
                        &who,
                        Some(AllyHp {
                            hp: v.hp,
                            max_hp: v.max_hp,
                        }),
                    ),
                    Report::State(SessionState::Offline(_)) => me.share_hp(&who, None),
                    _ => {}
                }
                if let Report::State(SessionState::Offline(off)) = &report {
                    let mut bots = me.bots.lock().expect("bots lock");
                    if bots.get(&who).is_some_and(|b| b.run == run) {
                        bots.remove(&who);
                    }
                    drop(bots);
                    me.record(
                        "bot_offline",
                        json!({"character": who, "why": format!("{off:?}")}),
                    );
                }
                let was_room = me
                    .cards
                    .lock()
                    .expect("cards lock")
                    .get(&who)
                    .and_then(|c| c.room.as_ref().map(|r| (r.map, r.room)));
                let was_unattended = me
                    .cards
                    .lock()
                    .expect("cards lock")
                    .get(&who)
                    .is_some_and(|c| c.driver == Some("unattended"));
                let rooms = GameRooms(Arc::clone(&me.gamedata));
                let places = me.places();
                if let Report::History(lines) = &report {
                    // The text history isn't the card's: no redraw for it.
                    me.add_text(&who, lines.iter().map(|l| (l.kind, l.text.clone())));
                } else {
                    let mut fresh = Vec::new();
                    me.card(&who, |card| {
                        let before = card.events_total();
                        card.report(&report, |m, r| rooms.room(m, r).map(|i| i.name));
                        // The room's shop, if any, for the sheet's Sell (#101).
                        if let (Report::Room { map, room }, Some(here)) =
                            (&report, card.room.as_mut())
                        {
                            here.shop = places.shop_kind((*map, *room)).map(str::to_owned);
                        }
                        fresh = card.events_since(before);
                    });
                    // The card's own notes go in the history too: lines sent, and changes.
                    me.add_text(
                        &who,
                        fresh.into_iter().map(|e| {
                            let kind = if e.starts_with("> ") { "sent" } else { "event" };
                            (kind, e)
                        }),
                    );
                }
                // A sheet or a coming and going changes who banks and how much it can carry.
                if matches!(report, Report::Sheet(_) | Report::State(_)) {
                    me.push_bankers();
                }
                // Each sheet part kept for the next start (#10).
                if let (Report::Sheet(part), Some(h)) = (&report, &me.history)
                    && let Err(e) = h.save_sheet(&who, part)
                {
                    me.record(
                        "history_error",
                        json!({"character": who, "error": e.to_string()}),
                    );
                }
                if matches!(report, Report::Room { .. }) {
                    me.bank_on_entering(&who, was_room);
                }
                // `@bank` from an allowed player: as the panel's button.
                if matches!(report, Report::BankAsked) {
                    let _ = me.order(&who, Order::BankRun);
                }
                if matches!(report, Report::ShopAsked) {
                    let _ = me.order(&who, Order::Shop);
                }
                // Shopping (#100): the banker came into a shop, or a member's sheet now shows
                // what it lacks.
                if matches!(report, Report::Room { .. }) {
                    me.shop_on_entering(&who, was_room);
                }
                if matches!(report, Report::Sheet(_)) {
                    me.shop_for_sheet(&who);
                }
                // The banker has a member's item to sell (#100): sold here if this shop buys it.
                if let Report::GotItem { item, .. } = &report
                    && me
                        .to_sell
                        .lock()
                        .expect("sell lock")
                        .get(&who)
                        .is_some_and(|l| l.iter().any(|i| i.eq_ignore_ascii_case(item)))
                {
                    me.sell_here(&who);
                }
                // Sold, or refused: off the list (#100).
                if let Report::SoldDone(items) = &report {
                    me.sold(&who, items);
                }
                // The banker gave a member its gear (#100): the member puts it on.
                if let Report::Handed { owner, item } = &report {
                    me.put_on(owner, item);
                }
                match &report {
                    // MudPlay dropped: a bot now, taking the page's orders.
                    Report::Unattended => {
                        if let Some(b) = me.bots.lock().expect("bots lock").get_mut(&who)
                            && b.run == run
                        {
                            b.seated = false;
                        }
                        me.record("unattended", json!({"character": who}));
                    }
                    // Where an unattended character is, for a rescue.
                    Report::Room { .. } if was_unattended => {
                        me.note_position(&who, "MudPlay left".into());
                    }
                    Report::State(SessionState::Offline(off)) if was_unattended => {
                        me.note_position(&who, view::offline_text(off));
                    }
                    _ => {}
                }
                let _ = me.events.send(BotEvent::Session {
                    name: who.clone(),
                    report,
                });
            }
        });
    }

    /// Keeps `name`'s HP, or lets it go, and passes it to every other character running
    /// (#126). A change only: the session reports vitals when its prompt changes.
    fn share_hp(&self, name: &str, hp: Option<AllyHp>) {
        {
            let mut known = self.hp.lock().expect("hp lock");
            match hp {
                Some(hp) => {
                    known.insert(name.to_owned(), hp);
                }
                None => {
                    known.remove(name);
                }
            }
        }
        for (other, b) in self.bots.lock().expect("bots lock").iter() {
            if other != name {
                b.handle.send(Command::Ally {
                    name: name.to_owned(),
                    hp,
                });
            }
        }
    }

    /// Tells each running member of a party with money who banks for it, what to keep and
    /// how many more coins the banker can carry (#98), when that changed since last told. A
    /// banker that isn't in play is none: nobody gives to it.
    pub(crate) fn push_bankers(&self) {
        let parties = self.parties();
        let mut want: BTreeMap<String, BankerWord> = BTreeMap::new();
        {
            let cards = self.cards.lock().expect("cards lock");
            for p in &parties {
                let Some(money) = &p.money else { continue };
                let banker = p
                    .banker
                    .as_ref()
                    .map(|b| b.name.clone())
                    .filter(|b| cards.get(b).is_some_and(|c| c.running));
                let room = banker
                    .as_ref()
                    .and_then(|b| cards.get(b))
                    .and_then(|c| c.sheet.coins_room);
                for m in &p.members {
                    want.insert(m.clone(), (banker.clone(), money.keep.0, room));
                }
            }
        }
        // Bots before the record, the order `attach` takes them in (it runs with bots held).
        let bots = self.bots.lock().expect("bots lock");
        let mut told = self.told_banker.lock().expect("told lock");
        for (name, b) in bots.iter() {
            if b.seated {
                continue;
            }
            let now = want.get(name).cloned().unwrap_or((None, 0, None));
            if told.get(name) != Some(&now) {
                b.handle.send(Command::Banker {
                    banker: now.0.clone(),
                    keep: now.1,
                    room: now.2,
                });
                told.insert(name.clone(), now);
            }
        }
    }

    /// `name`'s `banker_keeps` in copper, if it's the banker of a party with money (#99).
    fn banker_keeps(&self, name: &str) -> Option<u64> {
        self.parties().into_iter().find_map(|p| {
            let money = p.money.as_ref()?;
            let banker = p.banker.as_ref()?;
            (banker.name == name).then_some(money.banker_keeps.0)
        })
    }

    /// A bank run by itself (#99, design §15.5): the banker came into a bank from another
    /// room, and has money above `banker_keeps` or a member holds some above its `keep`. A
    /// banker played in MudPlay banks only when asked.
    fn bank_on_entering(&self, name: &str, was: Option<(u32, u32)>) {
        let Some(keeps) = self.banker_keeps(name) else {
            return;
        };
        let parties = self.parties();
        let Some(p) = parties
            .iter()
            .find(|p| p.banker.as_ref().is_some_and(|b| b.name == name))
        else {
            return;
        };
        let keep = p.money.as_ref().map_or(0, |m| m.keep.0);
        let due = {
            let cards = self.cards.lock().expect("cards lock");
            let Some(here) = cards.get(name).and_then(|c| c.room.clone()) else {
                return;
            };
            if here.shop.as_deref() != Some("bank") || was == Some((here.map, here.room)) {
                return;
            }
            let value = |n: &str| cards.get(n).and_then(|c| c.sheet.coins_value);
            value(name).is_none_or(|v| v > keeps)
                || p.members
                    .iter()
                    .filter(|m| *m != name)
                    .any(|m| value(m).is_some_and(|v| v > keep))
        };
        if !due {
            return;
        }
        let bots = self.bots.lock().expect("bots lock");
        if let Some(b) = bots.get(name).filter(|b| !b.seated) {
            b.handle.send(Command::BankRun { keeps });
            drop(bots);
            self.record(
                "bank_run",
                json!({"character": name, "by": "entering a bank"}),
            );
        }
    }

    /// What the banker `name` should buy in the shop it stands in (#100): each member's
    /// `gear:` item the shop sells, which the member's inventory sheet doesn't show. A member
    /// whose inventory hasn't been read yet wants nothing, so nothing is bought twice.
    fn wants_here(&self, name: &str) -> Vec<Purchase> {
        let Some(key) = self
            .cards
            .lock()
            .expect("cards lock")
            .get(name)
            .and_then(|c| c.room.as_ref().map(|r| (r.map, r.room)))
        else {
            return Vec::new();
        };
        let places = self.places();
        let sells = places.sells(key);
        if sells.is_empty() {
            return Vec::new();
        }
        let Some(party) = self
            .parties()
            .into_iter()
            .find(|p| p.banker.as_ref().is_some_and(|b| b.name == name))
        else {
            return Vec::new();
        };
        let mut wants = Vec::new();
        for m in &party.members {
            let Ok(c) = load_character(&self.file(m)) else {
                continue;
            };
            let carried: Vec<String> = {
                let cards = self.cards.lock().expect("cards lock");
                let Some(inv) = cards.get(m).and_then(|c| c.sheet.inventory.clone()) else {
                    continue;
                };
                inv.items
                    .iter()
                    .map(|i| i.name.to_ascii_lowercase())
                    .collect()
            };
            for g in &c.value.gear {
                let item = g.item.to_ascii_lowercase();
                if sells.iter().any(|s| s.eq_ignore_ascii_case(&item)) && !carried.contains(&item) {
                    wants.push(Purchase {
                        item: g.item.clone(),
                        owner: m.clone(),
                    });
                }
            }
        }
        wants
    }

    /// Shopping by itself (#100, design §15.6): the banker came into a shop from another
    /// room, and the shop sells something a member wants. A banker played in MudPlay shops
    /// only when asked.
    fn shop_on_entering(&self, name: &str, was: Option<(u32, u32)>) {
        let here = self.room_of(name);
        if here.is_none() || here == was || self.banker_keeps(name).is_none() {
            return;
        }
        // Sell first: what's on the list and bought here.
        self.sell_here(name);
        // A new visit: nothing asked for here yet.
        self.shop_asked
            .lock()
            .expect("shop lock")
            .insert(name.to_owned(), (here, Vec::new()));
        self.shop_by_itself(name, "entering a shop");
    }

    /// A sheet came in for `name`: if it's in a party whose banker is in a shop, the shop
    /// may sell what the sheet shows it lacks (#100).
    fn shop_for_sheet(&self, name: &str) {
        let banker = self.parties().into_iter().find_map(|p| {
            p.money.as_ref()?;
            let b = p.banker.as_ref()?.name.clone();
            p.members.iter().any(|m| m == name).then_some(b)
        });
        if let Some(b) = banker
            && self
                .room_of(&b)
                .is_some_and(|k| !self.places().sells(k).is_empty())
        {
            self.shop_by_itself(&b, "a member's sheet");
        }
    }

    fn room_of(&self, name: &str) -> Option<(u32, u32)> {
        self.cards
            .lock()
            .expect("cards lock")
            .get(name)
            .and_then(|c| c.room.as_ref().map(|r| (r.map, r.room)))
    }

    /// The sell order (#100): `name` gives `item` to its party's banker, who sells it at
    /// the next shop that buys it; the banker's own item goes straight on its list.
    fn sell(&self, name: &str, item: &str) -> Result<String, String> {
        let item = item.trim();
        let carried = self
            .cards
            .lock()
            .expect("cards lock")
            .get(name)
            .and_then(|c| c.sheet.inventory.clone())
            .is_some_and(|i| i.items.iter().any(|x| x.name.eq_ignore_ascii_case(item)));
        if !carried {
            return Err(format!("{name} doesn't carry {item}"));
        }
        let Some(banker) = self.parties().into_iter().find_map(|p| {
            p.money.as_ref()?;
            let b = p.banker.as_ref()?.name.clone();
            p.members.iter().any(|m| m == name).then_some(b)
        }) else {
            return Err(format!("{name}'s party has no banker to sell for it"));
        };
        if banker != name {
            if self.room_of(&banker).is_none() || self.room_of(&banker) != self.room_of(name) {
                return Err(format!(
                    "{banker}, the banker, isn't in the room with {name}"
                ));
            }
            let bots = self.bots.lock().expect("bots lock");
            let Some(b) = bots.get(name) else {
                return Err(format!("{name} isn't running"));
            };
            b.send_line(format!("give {item} to {banker}"));
            // The member's sheet shows it gone (#101).
            if !b.seated {
                b.handle.send(Command::RefreshSheet);
            }
        }
        let list = {
            let mut lists = self.to_sell.lock().expect("sell lock");
            let list = lists.entry(banker.clone()).or_default();
            list.push(item.to_owned());
            list.clone()
        };
        self.card(&banker, |c| c.sheet.to_sell = list);
        self.record(
            "sell",
            json!({"character": name, "item": item, "banker": banker}),
        );
        // The banker's own item sells now; a member's once the banker has it.
        if banker == name {
            self.sell_here(&banker);
        }
        Ok(if banker == name {
            format!("{name} sells {item} at the next shop that buys it")
        } else {
            format!("{name} gives {item} to {banker}, to sell")
        })
    }

    /// A sheet item action (#101): checked against the sheet, sent, then the sheet again
    /// (for a bot; a character played in MudPlay has its line injected, and its sheet fills
    /// when it types `i`).
    fn item_action(
        &self,
        name: &str,
        action: ItemAction,
        item: &str,
        to: Option<String>,
    ) -> Result<String, String> {
        let item = item.trim();
        let (place, room_shop) = {
            let cards = self.cards.lock().expect("cards lock");
            let c = cards
                .get(name)
                .ok_or_else(|| format!("no character {name}"))?;
            let found = c
                .sheet
                .inventory
                .as_ref()
                .and_then(|i| i.items.iter().find(|x| x.name.eq_ignore_ascii_case(item)))
                .map(|x| x.place.clone());
            (found, c.room.as_ref().and_then(|r| r.shop.clone()))
        };
        let Some(place) = place else {
            return Err(format!("{name}'s sheet doesn't show {item}"));
        };
        let line = match action {
            ItemAction::Give => {
                let to = to
                    .filter(|t| !t.trim().is_empty())
                    .ok_or_else(|| format!("give {item} to whom?"))?;
                if !to.chars().all(|ch| ch.is_ascii_alphanumeric()) {
                    return Err(format!("{to:?} isn't a character's name"));
                }
                format!("give {item} to {to}")
            }
            ItemAction::Equip => format!("equip {item}"),
            ItemAction::Remove if place.is_none() => {
                return Err(format!("{name} isn't wearing or holding {item}"));
            }
            ItemAction::Remove => format!("remove {item}"),
            ItemAction::Drop => format!("drop {item}"),
            ItemAction::Sell => {
                // A party's banker sells for it, at the banker's charm.
                let banker = self.parties().into_iter().find_map(|p| {
                    p.money.as_ref()?;
                    let b = p.banker.as_ref()?.name.clone();
                    p.members.iter().any(|m| m == name).then_some(b)
                });
                if banker.is_some() {
                    return self.sell(name, item);
                }
                if room_shop.is_none() {
                    return Err(format!(
                        "{name} isn't in a shop, and has no banker to sell for it"
                    ));
                }
                format!("sell {item}")
            }
        };
        let bots = self.bots.lock().expect("bots lock");
        let Some(b) = bots.get(name) else {
            return Err(format!("{name} isn't running"));
        };
        b.send_line(line.clone());
        if !b.seated {
            b.handle.send(Command::RefreshSheet);
        }
        drop(bots);
        self.record("item_action", json!({"character": name, "line": line}));
        Ok(format!("{name}: {line}"))
    }

    /// The banker's list items this shop buys (a shop buys what it sells), to sell now.
    fn sell_here(&self, banker: &str) {
        let Some(key) = self.room_of(banker) else {
            return;
        };
        let places = self.places();
        let sells = places.sells(key);
        let items: Vec<String> = self
            .to_sell
            .lock()
            .expect("sell lock")
            .get(banker)
            .map(|l| {
                l.iter()
                    .filter(|i| sells.iter().any(|s| s.eq_ignore_ascii_case(i)))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if items.is_empty() {
            return;
        }
        if let Some(b) = self
            .bots
            .lock()
            .expect("bots lock")
            .get(banker)
            .filter(|b| !b.seated)
        {
            b.handle.send(Command::Sell { items });
        }
    }

    /// Sold, or refused: off the banker's list.
    fn sold(&self, banker: &str, items: &[String]) {
        let list = {
            let mut lists = self.to_sell.lock().expect("sell lock");
            let list = lists.entry(banker.to_owned()).or_default();
            for item in items {
                if let Some(i) = list.iter().position(|x| x.eq_ignore_ascii_case(item)) {
                    list.remove(i);
                }
            }
            list.clone()
        };
        self.card(banker, |c| c.sheet.to_sell = list);
    }

    /// Sends the banker the wants of this shop it hasn't been asked for on this visit.
    fn shop_by_itself(&self, name: &str, why: &str) {
        let here = self.room_of(name);
        let wants: Vec<Purchase> = {
            let mut asked = self.shop_asked.lock().expect("shop lock");
            let visit = asked.entry(name.to_owned()).or_insert((here, Vec::new()));
            if visit.0 != here {
                *visit = (here, Vec::new());
            }
            let new: Vec<Purchase> = self
                .wants_here(name)
                .into_iter()
                .filter(|w| !visit.1.contains(w))
                .collect();
            visit.1.extend(new.iter().cloned());
            new
        };
        if wants.is_empty() {
            return;
        }
        let bots = self.bots.lock().expect("bots lock");
        if let Some(b) = bots.get(name).filter(|b| !b.seated) {
            b.handle.send(Command::Shop { wants });
            drop(bots);
            self.record("shop", json!({"character": name, "by": why}));
        }
    }

    /// `owner` was given `item` by its banker (#100): it puts it on, as its `gear:` says.
    fn put_on(&self, owner: &str, item: &str) {
        let Ok(c) = load_character(&self.file(owner)) else {
            return;
        };
        let Some(g) = c
            .value
            .gear
            .iter()
            .find(|g| g.item.eq_ignore_ascii_case(item))
        else {
            return;
        };
        if let Some(b) = self.bots.lock().expect("bots lock").get(owner) {
            b.handle.send(Command::PutOn {
                item: g.item.clone(),
                how: g.how,
            });
        }
    }

    /// Logs `name` off and waits for it. `None` if it had no session.
    pub async fn stop_bot(&self, name: &str) -> Option<Offline> {
        let bot = self.bots.lock().expect("bots lock").remove(name)?;
        self.record("bot_stop", json!({"character": name}));
        Some(self.log_off(bot).await)
    }

    async fn log_off(&self, bot: Bot) -> Offline {
        bot.handle.send(Command::Logoff);
        let limit = self.config.logoff_timeout + Duration::from_secs(5);
        match tokio::time::timeout(limit, bot.handle.finished()).await {
            Ok(off) => off,
            Err(_) => Offline::LogoffTimedOut,
        }
    }

    /// The orderly stop (design §4.4): every bot logs off at once, and the server waits for
    /// them. Returns how each one ended, by name.
    pub async fn shutdown(&self) -> Vec<(String, Offline)> {
        self.watcher.lock().expect("watcher lock").take();
        let bots = std::mem::take(&mut *self.bots.lock().expect("bots lock"));
        for bot in bots.values() {
            bot.handle.send(Command::Logoff);
        }
        let mut ended = Vec::new();
        for (name, bot) in bots {
            ended.push((name, self.log_off(bot).await));
        }
        let summary: Vec<_> = ended
            .iter()
            .map(|(n, o)| json!({"character": n, "ended": format!("{o:?}")}))
            .collect();
        self.record("shutdown", json!({ "bots": summary }));
        ended
    }

    /// Watches `characters/`, handing each edited file to [`Server::reload`], and
    /// `parties/`, reading the parties again on any change there, a removal too (#132).
    fn watch(self: &Arc<Self>, dir: &Path, parties: &Path) -> anyhow::Result<()> {
        let (tx, mut rx) = mpsc::unbounded_channel::<PathBuf>();
        let mut watcher =
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if let Ok(event) = res {
                    let edit = event.kind.is_modify() || event.kind.is_create();
                    for p in event.paths {
                        if edit || (in_parties(&p) && event.kind.is_remove()) {
                            let _ = tx.send(p);
                        }
                    }
                }
            })?;
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
        watcher.watch(parties, RecursiveMode::NonRecursive)?;
        *self.watcher.lock().expect("watcher lock") = Some(watcher);
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            // An editor, or `fs::write`, empties a file before writing it, and Linux's
            // watcher reports that half-written moment too. So changes are gathered until a
            // file has been quiet for `SETTLE`, and each changed file is read once, whole.
            while let Some(first) = rx.recv().await {
                let mut changed = std::collections::BTreeSet::from([first]);
                loop {
                    match tokio::time::timeout(SETTLE, rx.recv()).await {
                        Ok(Some(p)) => {
                            changed.insert(p);
                        }
                        Ok(None) => return,
                        Err(_) => break,
                    }
                }
                let Some(me) = me.upgrade() else { break };
                for path in changed.into_iter().filter(|p| !in_parties(p)) {
                    me.reload(&path);
                }
                // A party's members are named by character files, so either may change it.
                me.refresh_parties();
            }
        });
        Ok(())
    }

    /// An edited character file (design §5.1): a running bot gets the new config if it reads
    /// and changed; if it doesn't read, the bot keeps the old one and the error is reported.
    fn reload(&self, path: &Path) {
        let Some(name) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
            return;
        };
        if name.starts_with('.') {
            // The editor's half-written temporary file.
            return;
        }
        if path.extension().is_none_or(|e| e != "yaml") {
            // A `.yml` isn't read, but it gets a card saying so, unless its `.yaml` has one.
            let file = format!(
                "characters/{}",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
            );
            if let Some(f) = findings::unread_extension(&file)
                && path.exists()
                && !self.file(&name).exists()
            {
                self.record("file_ignored", json!({"file": file, "why": f.why}));
                self.card_unread(&name, format!("{file}: {}", f.why));
            }
            return;
        }
        let loaded = load_character(path);
        match &loaded {
            Ok(l) => self.card_for(&l.value),
            Err(e) => {
                let message = self.root_relative(&e.to_string());
                if !self.bots.lock().expect("bots lock").contains_key(&name) {
                    // A running bot's is recorded below, with the event.
                    self.record("config_error", json!({"character": name, "error": message}));
                }
                if path.exists() {
                    self.card_unread(&name, message);
                } else {
                    // Removed: a card it had says so, but none is made for it.
                    self.card(&name, |c| c.config_error = Some(message));
                }
            }
        }
        let mut bots = self.bots.lock().expect("bots lock");
        let Some(bot) = bots.get_mut(&name) else {
            return;
        };
        match loaded {
            Ok(l) if l.rev != bot.rev => {
                bot.rev = l.rev.clone();
                bot.handle.send(Command::Config {
                    statline: l.value.statline,
                    rev: l.rev.clone(),
                });
                drop(bots);
                self.record("config_changed", json!({"character": name, "rev": l.rev}));
            }
            Ok(_) => {}
            Err(e) => {
                drop(bots);
                let message = e.to_string();
                self.record("config_error", json!({"character": name, "error": message}));
                let _ = self.events.send(BotEvent::ConfigError { name, message });
            }
        }
    }
}

/// How each of a bot's log streams rolls: its own `[logging.<stream>]` table over the
/// shared `[logging]` settings (design §9.3).
pub fn log_rolls(logging: &Logging) -> StreamRolls {
    let roll = |stream: &str| {
        let r = logging.roll_for(stream);
        RollConfig {
            file_size: r.file_size,
            plain_files: r.plain_files,
            zip_archives: r.zip_archives,
        }
    };
    StreamRolls {
        wire: roll("wire"),
        transcript: roll("transcript"),
        decisions: roll("decisions"),
        events: roll("events"),
    }
}

/// Why the game data didn't open.
#[derive(Debug)]
pub(crate) enum GamedataError {
    /// No `gamedata.sqlite`, and no `silvermere.db` to import it from.
    Missing(PathBuf),
    Import(String),
    Open(String),
}

impl std::fmt::Display for GamedataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(p) => write!(f, "no game data: {} isn't there", p.display()),
            Self::Import(e) => write!(f, "importing the game data: {e}"),
            Self::Open(e) => write!(f, "opening the game data: {e}"),
        }
    }
}

/// `<root>/gamedata/gamedata.sqlite`, imported first from the `silvermere.db` that
/// `config` names when it's missing, or was written by a mudparty of another
/// [`mp_data::SCHEMA_VERSION`] (design §7.5); with the import's report when there was one.
pub(crate) fn open_gamedata(
    root: &Path,
    config: &ServerConfig,
) -> Result<(GameData, Option<mp_data::ImportReport>), GamedataError> {
    let path = root.join("gamedata").join("gamedata.sqlite");
    let mut imported = None;
    let current = path.exists()
        && GameData::open(&path)
            .and_then(|gd| gd.schema())
            .is_ok_and(|v| v == mp_data::SCHEMA_VERSION);
    if !current {
        let source = root.join(&config.gamedata.silvermere_db);
        if !source.exists() {
            return Err(GamedataError::Missing(source));
        }
        std::fs::create_dir_all(path.parent().expect("a folder"))
            .map_err(|e| GamedataError::Import(e.to_string()))?;
        imported = Some(
            mp_data::import(&source, &path).map_err(|e| GamedataError::Import(e.to_string()))?,
        );
    }
    let gd = GameData::open(&path).map_err(|e| GamedataError::Open(e.to_string()))?;
    Ok((gd, imported))
}

/// `mudparty-server places compile` (#63, design §14.4): writes `<root>/places/<area>.yaml`
/// for every area of the silvermere database `mudparty.toml` names, or for `area` alone.
/// The hand-written `<area>.local.yaml` files beside them are never touched. Returns each
/// area written, with its room count.
pub fn compile_places(root: &Path, area: Option<&str>) -> anyhow::Result<Vec<(String, usize)>> {
    let config = load_server(&root.join("mudparty.toml"))?.value;
    let db = root.join(&config.gamedata.silvermere_db);
    let areas = mp_data::places::compile(&db)?;
    if let Some(want) = area
        && !areas.iter().any(|a| a.area == want)
    {
        anyhow::bail!("{} has no area {want:?}", db.display());
    }
    let dir = root.join("places");
    std::fs::create_dir_all(&dir).with_context(|| dir.display().to_string())?;
    let mut written = Vec::new();
    for a in areas.iter().filter(|a| area.is_none_or(|w| a.area == w)) {
        a.write(&dir.join(format!("{}.yaml", a.area)))?;
        written.push((a.area.clone(), a.rooms.len()));
    }
    Ok(written)
}

/// `mudparty-server schema` (#66, design §14.9): writes the JSON Schemas for the files
/// written by hand into `dir`; returns the files written.
pub fn write_schemas(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
    let mut written = Vec::new();
    for (file, schema) in mp_config::schema::all() {
        let path = dir.join(file);
        std::fs::write(&path, mp_config::schema::to_text(&schema))
            .with_context(|| path.display().to_string())?;
        written.push(path);
    }
    Ok(written)
}

/// `1/2141` as `(1, 2141)`.
/// A file in `parties/` (#132), as the watcher names it.
pub(crate) fn in_parties(path: &Path) -> bool {
    path.parent()
        .and_then(|d| d.file_name())
        .is_some_and(|d| d == "parties")
}

fn room_key(text: &str) -> Option<(u32, u32)> {
    let (map, room) = text.trim().split_once('/')?;
    Some((map.trim().parse().ok()?, room.trim().parse().ok()?))
}

/// Whose party the bot joins: its `party.leader`, unless it leads.
fn party_for(c: &CharacterConfig) -> Option<PartySettings> {
    if c.party.role == PartyRole::Leader {
        return None;
    }
    Some(PartySettings {
        name: c.name.clone(),
        leader: c.party.leader.clone()?,
        retry: PARTY_RETRY,
    })
}

/// When the bot rests. Built whether or not `automation.rest` starts it on, so
/// `@auto-rest on` has something to switch on.
fn rest_for(c: &CharacterConfig) -> Option<RestSettings> {
    let tell = c.rest.tell_leader.then(|| c.party.leader.clone()).flatten();
    Some(RestSettings {
        start_when_any: c.rest.start_when_any,
        stop_when_all: c.rest.stop_when_all,
        command: c.rest.command.clone(),
        tell,
        // One rest command a round at most.
        retry: ROUND,
        sick_wait: SICK_WAIT,
    })
}

/// The room a place names (design §14.3): a room by number, a key (`1/2150`), or a place
/// in the compiled room files, looked for first in `area`.
pub(crate) fn place(places: &Places, p: &Place, area: Option<&str>) -> Result<(u32, u32), String> {
    match p {
        Place::Room { map, room, .. } => Ok((*map, *room)),
        Place::Named(name) => {
            if let Some(k) = room_key(name) {
                return Ok(k);
            }
            places.resolve(name, area).map_err(|e| e.to_string())
        }
    }
}

/// What a walk keeps out of (#64): rooms and the rooms of areas, exit kinds by name, and
/// the rooms it would rather not walk through. Places are looked for first in `area`.
pub(crate) fn route_rules(
    places: &Places,
    area: Option<&str>,
    rooms: &[Place],
    areas: &[String],
    exits: &[String],
    prefer_not: &BTreeMap<String, u32>,
) -> Result<RouteRules, String> {
    let mut rules = RouteRules::default();
    // The local files' avoided rooms, for every walk (#158).
    rules.avoid_rooms.extend(places.avoided().iter().copied());
    for r in rooms {
        rules.avoid_rooms.insert(place(places, r, area)?);
    }
    for a in areas {
        let keys = places
            .rooms_in(a)
            .ok_or_else(|| format!("no area {a:?} in places/"))?;
        rules.avoid_rooms.extend(keys);
    }
    for e in exits {
        let code = mp_data::places::exit_kind_code(e)
            .ok_or_else(|| format!("{e:?} isn't an exit kind"))?;
        rules.avoid_kinds.insert(code);
    }
    for (r, cost) in prefer_not {
        rules
            .prefer_not
            .insert(place(places, &Place::Named(r.clone()), area)?, *cost);
    }
    Ok(rules)
}

/// A circuit's lairs looked up (#67): each one's room and name, the room it's waited for in
/// (the nearest that isn't a lair, keeping out of `avoid`), and its respawn time, the rule's
/// own or else the compiled room file's. An error gives the field under the rule, and why.
pub(crate) fn circuit_lairs(
    places: &Places,
    area: Option<&str>,
    c: &CircuitRule,
    avoid: &BTreeSet<(u32, u32)>,
) -> Result<Vec<LairSettings>, (String, String)> {
    let mut lairs = Vec::new();
    for (j, l) in c.lairs.iter().enumerate() {
        let field = format!("lairs[{j}]");
        let at = place(places, l, area).map_err(|e| (field.clone(), e))?;
        let name = places
            .name_of(at)
            .map_or_else(|| format!("{}/{}", at.0, at.1), str::to_owned);
        let respawn = match c.respawn.get(&l.as_key()) {
            Some(d) => *d,
            None => {
                let give = format!("give one under the rule's respawn: (`{}: 4m`)", l.as_key());
                match places.lair_respawn(at) {
                    None => {
                        return Err((
                            field,
                            format!("{name} isn't a lair in places/, so how long it takes to fill isn't known: {give}"),
                        ));
                    }
                    Some(text) => parse_duration(text).map_err(|_| {
                        (
                            field.clone(),
                            format!("{name} fills at the game's default time, which places/ doesn't know: {give}"),
                        )
                    })?,
                }
            }
        };
        let wait_at = places.wait_room(at, avoid).ok_or_else(|| {
            (
                field.clone(),
                format!("nowhere to wait outside {name}: every room near it is a lair or avoided"),
            )
        })?;
        lairs.push(LairSettings {
            at,
            name,
            wait_at,
            respawn,
        });
    }
    Ok(lairs)
}

/// The router's rules for a walk: the engine's, with the character's level when known.
pub(crate) fn data_rules(rules: &RouteRules, level: Option<u32>) -> mp_data::RouteRules {
    let key = |(m, r): (u32, u32)| (i64::from(m), i64::from(r));
    mp_data::RouteRules {
        avoid_rooms: rules.avoid_rooms.iter().copied().map(key).collect(),
        avoid_kinds: rules.avoid_kinds.iter().copied().collect(),
        refused: rules.refused.iter().map(|&(r, d)| (key(r), d)).collect(),
        prefer_not: rules
            .prefer_not
            .iter()
            .map(|(&r, &c)| (key(r), c))
            .collect(),
        level,
    }
}

impl Server {
    /// A bot's routine (#65): its file read from `routines/` (or written inline), its
    /// parameters filled in and its places looked up; an error names what didn't read.
    fn routine_for(&self, c: &CharacterConfig) -> Result<Option<RoutineSettings>, String> {
        let Some(rr) = c.routine.as_ref() else {
            return Ok(None);
        };
        let r =
            load_routine(&self.root.join("routines"), &c.name, rr).map_err(|e| e.to_string())?;
        let area = r.places.as_deref();
        let at = |field: String, p: &Place| {
            place(&self.places(), p, area).map_err(|e| format!("routine {}: {field}: {e}", r.name))
        };
        let route = route_rules(
            &self.places(),
            area,
            &r.avoid.rooms,
            &r.avoid.areas,
            &r.avoid.exits,
            &r.prefer_not,
        )
        .map_err(|e| format!("routine {}: avoid: {e}", r.name))?;
        let mut rules = Vec::new();
        for (i, rule) in r.rules.iter().enumerate() {
            let field = format!("do[{i}].at");
            rules.push(match rule {
                RuleSpec::Rest(rest) => RuleSettings::Rest {
                    at: at(field, &rest.at)?,
                    when: rest.when,
                    // The character's own stop thresholds, unless the rule gives its own.
                    until: rest.until.unwrap_or(c.rest.stop_when_all),
                },
                RuleSpec::Circuit(circuit) => RuleSettings::Circuit(CircuitSettings {
                    lairs: circuit_lairs(&self.places(), area, circuit, &route.avoid_rooms)
                        .map_err(|(f, e)| format!("routine {}: do[{i}].{f}: {e}", r.name))?,
                    when: circuit.when,
                    wait: circuit.wait,
                    pick: circuit.pick,
                }),
                RuleSpec::Camp(camp) => RuleSettings::Camp {
                    at: at(field, &camp.at)?,
                    look_every: camp.look_every,
                },
                RuleSpec::Loop(l) => {
                    let mut waypoints = Vec::new();
                    for (j, w) in l.waypoints.iter().enumerate() {
                        waypoints.push(mp_engine::Waypoint {
                            at: at(format!("do[{i}].waypoints[{j}].at"), &w.at)?,
                            command: w.command.clone(),
                            delay: w.delay,
                            no_rest: w.no_rest,
                        });
                    }
                    RuleSettings::Loop(mp_engine::LoopSettings {
                        waypoints,
                        when: l.when,
                    })
                }
                // The character's gear, each item with the shops to buy it at: the one its
                // `at:` names, or those the compiled room files say sell it.
                RuleSpec::Gear(g) => {
                    let mut items = Vec::new();
                    for (j, gear) in c.gear.iter().enumerate() {
                        let shops = match &gear.at {
                            Some(shop) => vec![
                                place(&self.places(), shop, area)
                                    .map_err(|e| format!("{}: gear[{j}].at: {e}", c.name))?,
                            ],
                            None => self.places().shops_selling(&gear.item, area),
                        };
                        items.push(GearSettings {
                            item: gear.item.clone(),
                            how: gear.how,
                            shops,
                        });
                    }
                    RuleSettings::Gear {
                        items,
                        when: g.when,
                    }
                }
                // The trainer its `at:` names, or those the compiled room files say train
                // the character's class (#56).
                RuleSpec::Train(t) => RuleSettings::Train {
                    trainers: match &t.at {
                        Some(p) => vec![at(field, p)?],
                        None => self.places().trainers(c.class.as_deref(), area),
                    },
                    up_to: t.up_to,
                    when: t.when,
                },
            });
        }
        Ok(Some(RoutineSettings {
            rules,
            retry: ROUTINE_RETRY,
            kill_wait: KILL_WAIT,
            route,
            rooms: Some(Arc::new(GameRooms(Arc::clone(&self.gamedata)))),
            step_time: STEP_TIME,
            lair_clocks: self.history.clone().map(|h| h as Arc<dyn LairClocks>),
        }))
    }
}

/// Invites a bot by injecting `invite <bot>` as its leader, when the leader is played
/// through the proxy and in the game (design §6.5, `party.invite_by_injection`).
#[derive(Debug)]
struct SeatInviter(Weak<Server>);

impl Inviter for SeatInviter {
    fn invite(&self, leader: &str, bot: &str) -> bool {
        let Some(server) = self.0.upgrade() else {
            return false;
        };
        let Some(leader) = server
            .running()
            .into_iter()
            .find(|n| n.eq_ignore_ascii_case(leader))
        else {
            return false;
        };
        if !server.seat_in_game(&leader) {
            return false;
        }
        let done = server.inject(&leader, &format!("invite {bot}")).is_ok();
        server.record(
            "invite_by_injection",
            json!({"leader": leader, "bot": bot, "injected": done}),
        );
        done
    }
}

/// The game data's rooms, for a bot's `@where` and `@status`.
struct GameRooms(Arc<Mutex<Option<GameData>>>);

impl std::fmt::Debug for GameRooms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GameRooms")
    }
}

impl RoomBook for GameRooms {
    fn room(&self, map: u32, room: u32) -> Option<RoomInfo> {
        let gd = self.0.lock().expect("gamedata lock");
        let gd = gd.as_ref()?;
        let r = gd.room(map.into(), room.into()).ok()??;
        // Only what `Obvious exits:` shows: a hidden or text exit isn't told.
        let exits = gd
            .exits(map.into(), room.into())
            .unwrap_or_default()
            .into_iter()
            .filter(|e| matches!(e.shows_as, ShowsAs::Plain | ShowsAs::Door))
            .map(|e| e.dir)
            .collect();
        Some(RoomInfo {
            name: r.name,
            exits,
        })
    }

    fn route(
        &self,
        from: (u32, u32),
        to: (u32, u32),
        rules: &RouteRules,
    ) -> Result<Vec<mp_engine::WalkStep>, String> {
        let key = |(m, r): (u32, u32)| (i64::from(m), i64::from(r));
        let gd = self.0.lock().expect("gamedata lock");
        let gd = gd.as_ref().ok_or("no game data to plan a walk on")?;
        // With the level unknown (#56), the game decides a level exit.
        let rules = data_rules(rules, rules.level);
        let steps = gd
            .route_with(key(from), key(to), &rules)
            .map_err(|e| e.to_string())?;
        steps
            .into_iter()
            .map(|s| {
                Ok(mp_engine::WalkStep {
                    dir: s.dir,
                    to: (
                        u32::try_from(s.to_map).map_err(|e| e.to_string())?,
                        u32::try_from(s.to_room).map_err(|e| e.to_string())?,
                    ),
                    door: s.door,
                })
            })
            .collect()
    }
}

/// The `give` lines for the page's give-money order (#98): `25 silver` or `2 gold 5 silver`,
/// one line a coin as written, each at most 32,767; refused, with why, when it isn't money.
fn give_lines(to: &str, amount: &str) -> Result<Vec<String>, String> {
    let to = to.trim();
    if to.is_empty() || !to.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(format!("{to:?} isn't a character's name"));
    }
    mp_config::Coins::parse(amount)?;
    let words: Vec<&str> = amount.split_whitespace().collect();
    if words.len() == 1 {
        // A bare number is copper.
        let n: u64 = words[0]
            .parse()
            .map_err(|_| format!("{amount:?} isn't money"))?;
        if n == 0 || n > 32_767 {
            return Err(format!(
                "{n} copper isn't something one give moves (1 to 32,767)"
            ));
        }
        return Ok(vec![format!("give {n} copper to {to}")]);
    }
    let mut out = Vec::new();
    for pair in words.chunks(2) {
        let n: u64 = pair[0]
            .parse()
            .map_err(|_| format!("{amount:?} isn't money"))?;
        if n > 32_767 {
            return Err(format!(
                "{n} {} is more than one give moves (32,767)",
                pair[1]
            ));
        }
        if n > 0 {
            out.push(format!("give {n} {} to {to}", pair[1].to_ascii_lowercase()));
        }
    }
    if out.is_empty() {
        return Err("nothing to give".into());
    }
    Ok(out)
}
