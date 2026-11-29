//! mudparty's configuration (design §7): the server's `mudparty.toml`, each character's
//! YAML, each party's (§17.4), and `secrets.yaml`. Every file is checked when read, and an error names the file
//! and the field.

mod character;
mod error;
mod files;
mod money;
mod party;
mod place;
mod routine;
pub mod schema;
mod server;
mod units;

pub use character::{
    Amount, Automation, BOT_STATLINE, Channel, CharacterConfig, Combat, Gear, GearUse, HealRule,
    HealWhen, LevelBlock, Login, LoginStep, LoginSteps, Melee, Party, PartyRole, Pools, Remote,
    Require, Rest, RoomTier, Rule, Span, SpellRule, SpellWhen, StealthOpener, Tier, Unattended,
    Whom,
};
pub use error::ConfigError;
pub use files::{Loaded, Secrets, character_from_text, load_character, load_server, revision};
pub use money::{Banker, Coins, Money, pick_banker};
pub use party::{PartyFile, load_party, party_file_name};
pub use place::Place;
pub use routine::{
    Avoid, CampRule, CircuitRule, GearRule, LoopRule, Pick, RestRule, Routine, RoutineRef,
    RuleSpec, TrainRule, WaypointSpec, When, load_routine,
};
pub use server::{Game, GameData, Listen, Logging, RollOverride, ServerConfig, Stale, StreamRoll};
pub use units::{format_duration, parse_duration, parse_size};
