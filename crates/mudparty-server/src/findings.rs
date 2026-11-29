//! The validator's traps (#93): what a character file can hold that reads, and passes every
//! check of its shape, yet leaves the bot, or part of it, doing nothing. Each finding has a
//! level:
//!
//! - **error:** the bot can't run (a login with no password);
//! - **warning:** it runs, but part of it never does anything (targeting with nothing to
//!   attack with);
//! - **note:** probably not what was meant (`fight_back` as the only rule that starts a
//!   fight).
//!
//! None of them stops a bot or a save: what does is `check`'s problems. They're shown by
//! `mudparty-server check`, on the character's card, in the editor, and logged in
//! `logs/server.jsonl`.
//!
//! The class facts come from the game data's classes (`magery`, the kind of magic, and
//! `magelvl`, how far into it the class goes) and spells (the same two, and the level a
//! spell is learnt at). A class's weapon skill and whether it meditates aren't imported
//! yet, so those traps wait.

use std::fmt;

use mp_config::{CharacterConfig, Melee, Routine, Rule, RuleSpec, Secrets, Span};
use mp_data::{Class, GameData};
use serde::Serialize;

/// How much a finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// The bot can't run.
    Error,
    /// It runs, but part of it never does anything.
    Warning,
    /// Probably not what was meant.
    Note,
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        })
    }
}

/// One trap, at the setting it concerns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub level: Level,
    /// The file, named from the data root: `characters/Braven.yaml`.
    pub file: String,
    /// The setting, as `check` names fields (`combat.tiers[0].spell`); empty for the file
    /// as a whole.
    pub field: String,
    pub why: String,
}

impl fmt::Display for Finding {
    /// `warning: characters/Braven.yaml: combat: why`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.field.is_empty() {
            write!(f, "{}: {}: {}", self.level, self.file, self.why)
        } else {
            write!(
                f,
                "{}: {}: {}: {}",
                self.level, self.file, self.field, self.why
            )
        }
    }
}

/// What the findings are made against, beside the file itself.
pub struct Facts<'a> {
    pub secrets: &'a Secrets,
    /// The game data, when it opened; without it the class and spell traps aren't looked for.
    pub gd: Option<&'a GameData>,
    /// `mudparty.toml`'s `main_character`.
    pub main_character: Option<&'a str>,
    /// The character's routine, when it has one and it reads.
    pub routine: Option<&'a Routine>,
    /// The compiled room files say who keeps the shops (#89), so a `priority` glob leaves
    /// them alone.
    pub keepers_known: bool,
}

/// The finding for a file in `characters/` or `routines/` that the server doesn't read
/// because of its extension, such as `Braven.yml`; `file` is named from the data root.
pub fn unread_extension(file: &str) -> Option<Finding> {
    let (dir, name) = file.rsplit_once('/')?;
    if !matches!(dir, "characters" | "routines") {
        return None;
    }
    let (stem, ext) = name.rsplit_once('.')?;
    if ext == "yaml" || !(ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml")) {
        return None;
    }
    Some(Finding {
        level: Level::Warning,
        file: file.to_owned(),
        field: String::new(),
        why: format!("the server reads only .yaml files: rename it {dir}/{stem}.yaml"),
    })
}

/// The kind of magic a class or spell's `magery` is, as MajorMUD names them.
fn magic(magery: i64) -> String {
    match magery {
        1 => "mage".into(),
        2 => "priest".into(),
        3 => "druid".into(),
        4 => "bard".into(),
        5 => "kai".into(),
        n => format!("kind {n}"),
    }
}

/// The traps in character file `c`, named `file` from the data root.
pub fn character(c: &CharacterConfig, file: &str, facts: &Facts) -> Vec<Finding> {
    let mut out = Out {
        file,
        list: Vec::new(),
    };
    let main = facts.main_character == Some(c.name.as_str());
    let class = match (facts.gd, c.class.as_deref()) {
        (Some(gd), Some(name)) => gd.class_by_name(name).ok().flatten(),
        _ => None,
    };
    login(&mut out, c, facts, main);
    statline(&mut out, c);
    combat(&mut out, c, facts);
    if let (Some(gd), Some(class)) = (facts.gd, &class) {
        spells(&mut out, c, gd, class);
    }
    party(&mut out, c, facts);
    // Only a bot rests by itself: the main character rests in MudPlay, and a file with no
    // login never runs.
    if !main && c.login.is_some() {
        rest(&mut out, c, class.as_ref());
    }
    if c.autostart {
        out.add(
            Level::Warning,
            "autostart",
            "is no longer used: log characters in from the Characters page",
        );
    }
    out.list
}

struct Out<'a> {
    file: &'a str,
    list: Vec<Finding>,
}

impl Out<'_> {
    fn add(&mut self, level: Level, field: &str, why: impl Into<String>) {
        self.list.push(Finding {
            level,
            file: self.file.to_owned(),
            field: field.to_owned(),
            why: why.into(),
        });
    }
}

fn login(out: &mut Out, c: &CharacterConfig, facts: &Facts, main: bool) {
    let Some(l) = &c.login else {
        return;
    };
    if main {
        out.add(
            Level::Note,
            "login",
            format!(
                "{} is the main character, played in MudPlay, so its login is never used",
                c.name
            ),
        );
    } else if facts.secrets.password(&l.account).is_none() {
        out.add(
            Level::Error,
            "login.account",
            format!(
                "no password for account {:?} in secrets.yaml, so the bot can't log in",
                l.account
            ),
        );
    }
}

fn statline(out: &mut Out, c: &CharacterConfig) {
    let missing: Vec<&str> = ["%h", "%H", "%m", "%M"]
        .into_iter()
        .filter(|t| !c.statline.contains(t))
        .collect();
    if !missing.is_empty() {
        out.add(
            Level::Warning,
            "statline",
            format!(
                "has no {}: HP and MP can't be read from the prompt, so neither resting nor percentages work",
                missing.join(", ")
            ),
        );
    }
}

fn combat(out: &mut Out, c: &CharacterConfig, facts: &Facts) {
    let combat = &c.combat;
    let attacks = combat.melee != Melee::None
        || !combat.tiers.is_empty()
        || !combat.room_tiers.is_empty()
        || combat.by_level.iter().any(|b| !b.spells.is_empty());
    if !combat.targeting.is_empty() && !attacks {
        out.add(
            Level::Warning,
            "combat",
            "targeting picks targets, but with no melee and no spells the bot never attacks; set `melee: a`, or add a spell",
        );
    }
    // The rules that start a fight by themselves; `kill_order` waits to be told.
    let starters: Vec<&Rule> = combat
        .targeting
        .iter()
        .filter(|r| match r {
            Rule::KillOrder(_) => false,
            Rule::Priority(names) => !names.is_empty(),
            Rule::AssistLeader(on) | Rule::FightBack(on) => *on,
        })
        .collect();
    if matches!(starters.as_slice(), [Rule::FightBack(_)]) {
        out.add(
            Level::Note,
            "combat.targeting",
            "fight_back is the only rule that starts a fight by itself, and it rarely fires until #85: add a priority list or assist_leader",
        );
    }
    let everything = combat.targeting.iter().any(|r| match r {
        Rule::Priority(names) => names.iter().any(|n| n.trim() == "*"),
        _ => false,
    });
    let errands = facts.routine.is_some_and(|r| {
        r.rules
            .iter()
            .any(|x| matches!(x, RuleSpec::Gear(_) | RuleSpec::Train(_)))
    });
    if everything && errands && !facts.keepers_known {
        out.add(
            Level::Warning,
            "combat.targeting",
            "priority [\"*\"] would attack shopkeepers and trainers on the routine's errands in town: no compiled room files say who keeps them (#89); run places compile, or name the monsters",
        );
    }
}

/// Each spell the combat names against the class: its kind of magic, how far into it the
/// class goes, and, in a `by_level` block, the level it's learnt at.
fn spells(out: &mut Out, c: &CharacterConfig, gd: &GameData, class: &Class) {
    let combat = &c.combat;
    let mut named: Vec<(String, &str, Option<Span>)> = Vec::new();
    for (i, b) in combat.by_level.iter().enumerate() {
        for (j, r) in b.spells.iter().enumerate() {
            named.push((
                format!("combat.by_level[{i}].spells[{j}].cast"),
                &r.cast,
                Some(b.levels),
            ));
        }
        for (j, h) in b.heals.iter().enumerate() {
            named.push((
                format!("combat.by_level[{i}].heals[{j}].cast"),
                &h.cast,
                Some(b.levels),
            ));
        }
    }
    for (i, t) in combat.tiers.iter().enumerate() {
        named.push((format!("combat.tiers[{i}].spell"), &t.spell, None));
    }
    for (i, t) in combat.room_tiers.iter().enumerate() {
        named.push((format!("combat.room_tiers[{i}].spell"), &t.spell, None));
    }
    let who = &class.name;
    for (field, cast, levels) in named {
        // A code the game data hasn't is `check`'s problem already.
        let Ok(all) = gd.spells_by_short(cast) else {
            continue;
        };
        if all.is_empty() {
            continue;
        }
        let castable: Vec<_> = all
            .iter()
            .filter(|s| s.magery != 0 && s.magery == class.magery && s.magelvl <= class.magelvl)
            .collect();
        if castable.is_empty() {
            let why = if class.magery == 0 {
                format!("`{cast}` isn't a {who} spell: a {who} has no magic")
            } else if let Some(s) = all.iter().find(|s| s.magery == class.magery) {
                format!(
                    "`{cast}` needs {} magic of level {}, and a {who}'s goes to {}",
                    magic(s.magery),
                    s.magelvl,
                    class.magelvl
                )
            } else {
                match all.iter().find(|s| s.magery != 0) {
                    Some(s) => format!(
                        "`{cast}` is {} magic, and a {who}'s is {}",
                        magic(s.magery),
                        magic(class.magery)
                    ),
                    None => format!("`{cast}` isn't a {who} spell"),
                }
            };
            out.add(Level::Warning, &field, why);
            continue;
        }
        let learnt = castable.iter().map(|s| s.level).min().unwrap_or(0);
        if let Some(Span { to: Some(to), .. }) = levels
            && learnt > i64::from(to)
        {
            out.add(
                Level::Warning,
                &field,
                format!("`{cast}` is learnt at level {learnt}, but this block ends at level {to}"),
            );
        }
    }
}

fn party(out: &mut Out, c: &CharacterConfig, facts: &Facts) {
    let p = &c.party;
    if let Some(leader) = &p.leader {
        if c.routine.is_some() {
            out.add(
                Level::Warning,
                "party.leader",
                "the routine walks the bot while its leader drags it along: give it a leader or a routine",
            );
        }
        if !c
            .remote
            .allow
            .iter()
            .any(|a| a.eq_ignore_ascii_case(leader))
        {
            out.add(
                Level::Note,
                "remote.allow",
                format!("{leader}, the leader, isn't on it, so it can't @ command this bot"),
            );
        }
    }
    if p.invite_by_injection {
        let leader = p.leader.as_deref();
        let main = facts.main_character;
        let fine = matches!((leader, main), (Some(l), Some(m)) if l.eq_ignore_ascii_case(m));
        if !fine {
            let why = match main {
                Some(m) => format!(
                    "only the main character, {m}, played through MudPlay, invites by injection, and it isn't the leader"
                ),
                None => {
                    "only the main character invites by injection, and mudparty.toml names none"
                        .to_owned()
                }
            };
            out.add(Level::Note, "party.invite_by_injection", why);
        }
    }
}

fn rest(out: &mut Out, c: &CharacterConfig, class: Option<&Class>) {
    let start = &c.rest.start_when_any;
    if c.automation.rest && start.hp.is_none() && start.mp.is_none() && c.routine.is_none() {
        out.add(
            Level::Note,
            "rest.start_when_any",
            "resting is on, but nothing says when to start and no routine rests it, so the bot never rests",
        );
    }
    if let Some(class) = class
        && class.magery == 0
        && start.mp.is_some()
    {
        out.add(
            Level::Note,
            "rest.start_when_any.mp",
            format!("a {} has no mana, so this never starts a rest", class.name),
        );
    }
}
