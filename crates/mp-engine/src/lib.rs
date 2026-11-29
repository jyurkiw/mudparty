//! mudparty's automation (design §6): the login state machine, the combat
//! engine and the session runner.

mod bank;
mod capture;
mod combat;
mod flee;
mod give;
mod history;
mod login;
mod pacing;
mod party;
mod pickup;
mod remote;
mod rest;
mod routine;
mod session;
mod sheet;
mod shop;
mod shopping;
mod walk;

pub use bank::{BankRun, BankSettings};
pub use capture::{Captured, Capturer};
pub use combat::{AllyHp, Combat, CombatSettings, SpellFacts};
pub use flee::Flee;
pub use give::{GiveSettings, Giver};
pub use history::{HistLine, HistoryFilter};
pub use login::{Login, LoginAction, LoginFailure, LoginSettings, ScriptStep};
pub use pacing::{Action, Pacer, PacingSettings};
pub use party::{PartyJoin, PartySettings, PartyState};
pub use pickup::Pickup;
pub use remote::{
    AutoSwitch, BotView, Effect, ExpKnown, Query, Remote, RemoteSettings, RoomBook, RoomInfo,
    exp_reply, status_reply, where_reply,
};
pub use rest::{RestSettings, Rester};
pub use routine::{
    CircuitSettings, GearSettings, Goal, LairClocks, LairSettings, LoopSettings, Routine,
    RoutinePart, RoutineSettings, RuleSettings, Seen, TrainEnd, Waypoint,
};
pub use session::{
    AutoState, Command, Inviter, LiveConfig, Offline, Report, Seat, SeatInput, SessionHandle,
    SessionSpec, SessionState, StatlineStore, Upstream, spawn, spawn_seated,
};
pub use sheet::{
    Coins, Encumbrance, Experience, Inventory, KnownSpell, Magic, SheetItem, SheetPart,
    SheetReader, Stat, Status,
};
pub use shop::{Carried, EquipState, Equipper, InventoryReader, parse_carried};
pub use shopping::{Purchase, ShopSettings, Shopper};
pub use walk::{RouteRules, WalkState, WalkStep, Walker};
