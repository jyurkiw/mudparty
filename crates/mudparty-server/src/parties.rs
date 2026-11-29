//! Party files on the server (#132, design §17.4, §17.6): `parties/<file>.yaml`, read and
//! watched, and written whole by the page's party orders; a member's leader taken from its
//! party; logging in and out by party.
//!
//! Every order reads the files from disk before it writes, so two pages open at once (or a
//! hand edit the watcher hasn't passed on yet) can't be undone unseen. The server keeps the
//! parties it last read for the feed, read again on each change in `parties/` and after
//! each order.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mp_config::{
    Banker, CharacterConfig, ConfigError, Money, PartyFile, PartyRole, party_file_name, pick_banker,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Server;
use crate::editor::write_atomic;

/// How long a party's login waits between one member and the next, so the leader is in the
/// game first. The members' party join asks again until it's there (design §6.5).
const LOGIN_GAP: Duration = Duration::from_secs(1);

/// A party as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartyView {
    /// Its name as typed; for a file that doesn't read, the file's name.
    pub name: String,
    /// Its file in `parties/`, without `.yaml`: what the party orders name it by.
    pub file: String,
    /// Who the others follow: the named leader if it's a member, else the first member.
    pub leader: Option<String>,
    /// As the file lists them, in order.
    pub members: Vec<String>,
    /// What's wrong with it: a file that doesn't read, a member with no character file, a
    /// leader who isn't a member, a member who's in another party first.
    pub problems: Vec<String>,
    /// Members listed here who are in an earlier party (by file name), and stay there.
    #[serde(skip)]
    elsewhere: Vec<String>,
    /// Its money settings (#97, design §15.2), as the file holds them.
    pub money: Option<Money>,
    /// Who banks for it now, and why: picked as the feed is made, since charm comes from the
    /// members' sheets. None without money settings, or with no member to pick yet.
    pub banker: Option<BankerView>,
}

/// The party's banker, and why it's the one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BankerView {
    pub name: String,
    /// `named in the party file`, or `the most charm, 75`.
    pub why: String,
}

impl PartyView {
    /// Whether `name` is in this party: listed, and not in an earlier party first.
    fn has(&self, name: &str) -> bool {
        self.members.iter().any(|m| m == name) && !self.elsewhere.iter().any(|m| m == name)
    }
}

/// A party order from the page (design §17.6). A party is named by its file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "order", rename_all = "snake_case")]
pub enum PartyOrder {
    /// A new party, with nobody in it.
    PartyNew { name: String },
    /// A new name for a party, and so a new file.
    PartyRename { party: String, name: String },
    /// Removes the party's file; its members go back to the pool, logged in or not.
    PartyDelete { party: String },
    /// Moves a character into a party, out of any other; `null` takes it out of all.
    PartyMove {
        character: String,
        party: Option<String>,
    },
    /// Makes a member the leader.
    PartyLeader { party: String, character: String },
    /// Logs in every member not in play, the leader first.
    PartyLogin { party: String },
    /// Logs out every member the server runs, the leader last.
    PartyLogout { party: String },
}

impl PartyOrder {
    /// The party it names, by its file.
    fn party(&self) -> Option<&str> {
        match self {
            Self::PartyNew { .. } => None,
            Self::PartyMove { party, .. } => party.as_deref(),
            Self::PartyRename { party, .. }
            | Self::PartyDelete { party }
            | Self::PartyLeader { party, .. }
            | Self::PartyLogin { party }
            | Self::PartyLogout { party } => Some(party),
        }
    }
}

/// Every file in `parties/`, by file name, read or with why not.
fn read_all(dir: &Path) -> Vec<(String, Result<PartyFile, ConfigError>)> {
    let mut out: Vec<(String, Result<PartyFile, ConfigError>)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            let stem = p.file_stem()?.to_str()?.to_owned();
            (p.extension()? == "yaml" && !stem.starts_with('.')).then(|| {
                let read = mp_config::load_party(&p).map(|l| l.value);
                (stem, read)
            })
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The parties as the page shows them, with what's wrong with each, given the characters
/// that have files.
fn views(files: Vec<(String, Result<PartyFile, ConfigError>)>, known: &[String]) -> Vec<PartyView> {
    let mut first: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    for (stem, read) in files {
        let p = match read {
            Ok(p) => p,
            Err(e) => {
                out.push(PartyView {
                    name: stem.clone(),
                    file: stem,
                    leader: None,
                    members: Vec::new(),
                    problems: vec![match e.field {
                        Some(f) => format!("{f}: {}", e.message),
                        None => e.message,
                    }],
                    elsewhere: Vec::new(),
                    money: None,
                    banker: None,
                });
                continue;
            }
        };
        let mut problems = Vec::new();
        let mut elsewhere = Vec::new();
        if let Ok(want) = party_file_name(&p.name)
            && want != stem
        {
            problems.push(format!(
                "named {:?}, so its file should be {want}.yaml",
                p.name
            ));
        }
        for m in &p.members {
            if !known.iter().any(|k| k == m) {
                problems.push(format!("{m} has no character file"));
            }
            match first.get(m) {
                Some(f) => {
                    problems.push(format!("{m} is in {f} first, and stays there"));
                    elsewhere.push(m.clone());
                }
                None => {
                    first.insert(m.clone(), p.name.clone());
                }
            }
        }
        let leader = match &p.leader {
            Some(l) if p.members.contains(l) => Some(l.clone()),
            Some(l) => {
                problems.push(format!("the leader, {l}, isn't a member"));
                p.members.first().cloned()
            }
            None => p.members.first().cloned(),
        };
        if let Some(Money {
            banker: Banker::Named(b),
            ..
        }) = &p.money
            && !p.members.iter().any(|m| m.eq_ignore_ascii_case(b))
        {
            problems.push(format!("the banker, {b}, isn't a member"));
        }
        out.push(PartyView {
            name: p.name,
            file: stem,
            leader,
            members: p.members,
            problems,
            elsewhere,
            money: p.money,
            banker: None,
        });
    }
    out
}

impl Server {
    fn parties_dir(&self) -> PathBuf {
        self.root.join("parties")
    }

    fn party_path(&self, file: &str) -> PathBuf {
        self.parties_dir().join(format!("{file}.yaml"))
    }

    /// The parties, read from disk now.
    fn read_parties(&self) -> Vec<PartyView> {
        let known: Vec<String> = self
            .cards
            .lock()
            .expect("cards lock")
            .keys()
            .cloned()
            .collect();
        views(read_all(&self.parties_dir()), &known)
    }

    /// Every party, as last read, by file name, each with its banker as the members' sheets
    /// show them now (#97).
    pub fn parties(&self) -> Vec<PartyView> {
        let mut parties = self.parties.lock().expect("parties lock").clone();
        let cards = self.cards.lock().expect("cards lock");
        let charm = |name: &str| {
            cards
                .get(name)
                .and_then(|c| c.sheet.status.as_ref())
                .map(|s| s.charm.value)
        };
        for p in &mut parties {
            let Some(money) = &p.money else { continue };
            let members: Vec<String> = p
                .members
                .iter()
                .filter(|m| !p.elsewhere.contains(m))
                .cloned()
                .collect();
            p.banker = pick_banker(&money.banker, &members, charm)
                .map(|(name, why)| BankerView { name, why });
        }
        parties
    }

    /// Reads the parties again, and each card's party with them.
    pub(crate) fn refresh_parties(&self) {
        let parties = self.read_parties();
        {
            let mut cards = self.cards.lock().expect("cards lock");
            for (name, card) in cards.iter_mut() {
                let p = parties.iter().find(|p| p.has(name));
                card.party_file = p.map(|p| p.file.clone());
                card.next_leader = match p {
                    Some(p) => p.leader.clone().filter(|l| l != name),
                    None => card.own_leader.clone(),
                };
            }
        }
        *self.parties.lock().expect("parties lock") = parties;
        self.changed.send_modify(|n| *n += 1);
        self.push_bankers();
    }

    /// `c` as its party plays it (design §17.4): the party file's leader in place of the
    /// character's own `party.leader`, and the party's other members allowed its @ commands,
    /// so the leader invites them and they can ask it to wait. A character in no party is as
    /// its file says.
    pub(crate) fn with_party(&self, c: &CharacterConfig) -> CharacterConfig {
        let mut c = c.clone();
        let parties = self.read_parties();
        let Some(p) = parties.iter().find(|p| p.has(&c.name)) else {
            return c;
        };
        let Some(leader) = p.leader.clone() else {
            return c;
        };
        if leader == c.name {
            c.party.role = PartyRole::Leader;
            c.party.leader = None;
        } else {
            c.party.role = PartyRole::Member;
            c.party.leader = Some(leader);
        }
        for m in &p.members {
            if *m != c.name && !c.remote.allow.iter().any(|a| a.eq_ignore_ascii_case(m)) {
                c.remote.allow.push(m.clone());
            }
        }
        c
    }

    /// Carries out a party order from the page. `Ok` says what was done; `Err` why not.
    pub fn party_order(self: &Arc<Self>, order: PartyOrder) -> Result<String, String> {
        self.record("party_order", json!({"order": format!("{order:?}")}));
        // A party is named by its file in parties/, and nothing else (no `..`, no `/`).
        if let Some(f) = order.party()
            && (f.is_empty()
                || !f
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(format!("no party {f}"));
        }
        let done = match order {
            PartyOrder::PartyLogin { party } => return self.party_login(&party),
            PartyOrder::PartyLogout { party } => return self.party_logout(&party),
            write => {
                let _writing = self.party_writes.lock().expect("party writes lock");
                self.party_write(write)
            }
        };
        self.refresh_parties();
        done
    }

    /// A party's file as it is on disk now.
    fn party_file(&self, file: &str) -> Result<PartyFile, String> {
        let path = self.party_path(file);
        if !path.exists() {
            return Err(format!("no party {file}"));
        }
        mp_config::load_party(&path)
            .map(|l| l.value)
            .map_err(|e| format!("{file}.yaml doesn't read: {}", e.message))
    }

    fn write_party(&self, file: &str, p: &PartyFile) -> Result<(), String> {
        std::fs::create_dir_all(self.parties_dir()).map_err(|e| e.to_string())?;
        write_atomic(&self.party_path(file), &p.to_yaml())
    }

    /// A file for a party named `name`, which no other party has (`but` aside).
    fn free_file(&self, name: &str, but: Option<&str>) -> Result<String, String> {
        let file = party_file_name(name)?;
        if Some(file.as_str()) != but && self.party_path(&file).exists() {
            let taken = self
                .party_file(&file)
                .map(|p| p.name)
                .unwrap_or_else(|_| file.clone());
            return Err(format!(
                "{:?} would be {file}.yaml, which {taken:?} has",
                name.trim()
            ));
        }
        Ok(file)
    }

    fn party_write(&self, order: PartyOrder) -> Result<String, String> {
        match order {
            PartyOrder::PartyNew { name } => {
                let file = self.free_file(&name, None)?;
                let p = PartyFile::new(&name);
                self.write_party(&file, &p)?;
                Ok(format!("{} made", p.name))
            }
            PartyOrder::PartyRename { party, name } => {
                let mut p = self.party_file(&party)?;
                let file = self.free_file(&name, Some(&party))?;
                let was = std::mem::replace(&mut p.name, name.trim().to_owned());
                self.write_party(&file, &p)?;
                if file != party {
                    std::fs::remove_file(self.party_path(&party)).map_err(|e| e.to_string())?;
                }
                Ok(format!("{was} is now {}", p.name))
            }
            PartyOrder::PartyDelete { party } => {
                let name = self.party_file(&party).map(|p| p.name).or_else(|e| {
                    self.party_path(&party)
                        .exists()
                        .then(|| party.clone())
                        .ok_or(e)
                })?;
                std::fs::remove_file(self.party_path(&party)).map_err(|e| e.to_string())?;
                Ok(format!("{name} deleted"))
            }
            PartyOrder::PartyMove { character, party } => self.party_move(&character, party),
            PartyOrder::PartyLeader { party, character } => {
                let mut p = self.party_file(&party)?;
                if !p.members.contains(&character) {
                    return Err(format!("{character} isn't in {}", p.name));
                }
                p.leader = Some(character.clone());
                self.write_party(&party, &p)?;
                Ok(format!("{character} leads {}", p.name))
            }
            PartyOrder::PartyLogin { .. } | PartyOrder::PartyLogout { .. } => {
                unreachable!("not a write")
            }
        }
    }

    fn party_move(&self, character: &str, party: Option<String>) -> Result<String, String> {
        if !self
            .cards
            .lock()
            .expect("cards lock")
            .contains_key(character)
        {
            return Err(format!("no character {character}"));
        }
        let mut target = match &party {
            Some(f) => Some(self.party_file(f)?),
            None => None,
        };
        let files: Vec<(String, PartyFile)> = read_all(&self.parties_dir())
            .into_iter()
            .filter_map(|(f, r)| r.ok().map(|p| (f, p)))
            .collect();
        let was: Vec<&String> = files
            .iter()
            .filter(|(_, p)| p.members.iter().any(|m| m == character))
            .map(|(f, _)| f)
            .collect();
        if was.len() <= 1 && was.first().map(|f| f.as_str()) == party.as_deref() {
            return Ok(match &target {
                Some(p) => format!("{character} is already in {}", p.name),
                None => format!("{character} is already in no party"),
            });
        }
        // Out of every other party, then into this one.
        for (f, p) in &files {
            if Some(f) == party.as_ref() || !p.members.iter().any(|m| m == character) {
                continue;
            }
            let mut p = p.clone();
            p.members.retain(|m| m != character);
            if p.leader.as_deref() == Some(character) {
                p.leader = None;
            }
            self.write_party(f, &p)?;
        }
        match (&party, &mut target) {
            (Some(f), Some(p)) => {
                if !p.members.iter().any(|m| m == character) {
                    p.members.push(character.to_owned());
                    self.write_party(f, p)?;
                }
                Ok(format!("{character} joined {}", p.name))
            }
            _ => Ok(format!("{character} is in no party")),
        }
    }

    /// Logs in every member that isn't in play, the leader first, a moment apart. A member
    /// the server can't log in (the main character, one with no password) is passed over,
    /// and the answer says so.
    fn party_login(self: &Arc<Self>, file: &str) -> Result<String, String> {
        let p = self
            .read_parties()
            .into_iter()
            .find(|p| p.file == file)
            .ok_or_else(|| format!("no party {file}"))?;
        let mut order: Vec<String> = p.leader.iter().cloned().collect();
        order.extend(
            p.members
                .iter()
                .filter(|m| Some(*m) != p.leader.as_ref())
                .cloned(),
        );
        let running = self.running();
        let mut go = Vec::new();
        let mut not = Vec::new();
        {
            let cards = self.cards.lock().expect("cards lock");
            for m in order.into_iter().filter(|m| p.has(m)) {
                match cards.get(&m) {
                    _ if running.contains(&m) => {}
                    Some(c) if c.can_log_in => go.push(m),
                    Some(c) if c.main => not.push(format!("{m} (main character, MudPlay)")),
                    Some(c) if !c.bot => not.push(format!("{m} (no login)")),
                    Some(_) => not.push(format!("{m} (no password)")),
                    None => not.push(format!("{m} (no character file)")),
                }
            }
        }
        if go.is_empty() {
            return Err(format!("nobody in {} to log in", p.name));
        }
        let me = Arc::clone(self);
        let names = go.clone();
        tokio::spawn(async move {
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    tokio::time::sleep(LOGIN_GAP).await;
                }
                if let Err(e) = me.start_bot(name) {
                    me.record(
                        "party_login_failed",
                        json!({"character": name, "error": e.to_string()}),
                    );
                }
            }
        });
        let mut said = format!("{} logging in: {}", p.name, go.join(", "));
        if !not.is_empty() {
            said.push_str(&format!("; not {}", not.join(", ")));
        }
        Ok(said)
    }

    /// Logs out every member the server runs (not one played in MudPlay), the leader last.
    fn party_logout(self: &Arc<Self>, file: &str) -> Result<String, String> {
        let p = self
            .read_parties()
            .into_iter()
            .find(|p| p.file == file)
            .ok_or_else(|| format!("no party {file}"))?;
        let running = self.running();
        let out: Vec<String> = p
            .members
            .iter()
            .filter(|m| p.has(m) && running.contains(m) && !self.seated(m))
            .cloned()
            .collect();
        if out.is_empty() {
            return Err(format!("nobody in {} to log out", p.name));
        }
        let leader = p.leader.clone();
        let me = Arc::clone(self);
        let names = out.clone();
        tokio::spawn(async move {
            let (last, first): (Vec<String>, Vec<String>) =
                names.into_iter().partition(|n| Some(n) == leader.as_ref());
            futures_util::future::join_all(first.iter().map(|n| me.stop_bot(n))).await;
            for n in last {
                me.stop_bot(&n).await;
            }
        });
        Ok(format!("{} logging off: {}", p.name, out.join(", ")))
    }
}

/// What's wrong with the party `p` as `parties/<stem>.yaml`, beside the other party files
/// and the character files on the data root `root`: what `check` says of a party file.
pub(crate) fn party_problems(root: &Path, stem: &str, p: PartyFile) -> Vec<String> {
    let mut files: Vec<_> = read_all(&root.join("parties"))
        .into_iter()
        .filter(|(f, _)| f != stem)
        .collect();
    files.push((stem.to_owned(), Ok(p)));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let known: Vec<String> = std::fs::read_dir(root.join("characters"))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            (p.extension()? == "yaml").then(|| p.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    views(files, &known)
        .into_iter()
        .find(|v| v.file == stem)
        .map(|v| v.problems)
        .unwrap_or_default()
}
