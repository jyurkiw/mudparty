//! A party's file, `parties/<file>.yaml` (#132, design §17.4): the characters who play
//! together, in order, and the one the others follow in the game. The Characters page writes
//! these whole; one written by hand reads the same. The party's money settings (#97, design
//! §15.2) are in it too; the director's (#59) come later.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::files::{Loaded, revision};
use crate::money::Money;

/// The longest a party's name may be.
const NAME_MAX: usize = 30;

/// One party's file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "mudparty party file")]
pub struct PartyFile {
    pub schema: u32,
    /// The party's name as typed: 1 to 30 letters, digits, spaces, `-` or `_`. The file is
    /// named after it: `Arena crew` is `arena-crew.yaml`.
    pub name: String,
    /// The member the others follow in the game. Left out, it's the first member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    /// Character names, in order. A character is in one party at most.
    #[serde(default)]
    pub members: Vec<String>,
    /// Who banks for the party and what each member keeps (#97); none, no banker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub money: Option<Money>,
}

impl PartyFile {
    /// A new party, with nobody in it.
    pub fn new(name: &str) -> Self {
        Self {
            schema: 1,
            name: name.trim().to_owned(),
            leader: None,
            members: Vec::new(),
            money: None,
        }
    }

    /// Reads and checks a party's YAML.
    pub fn from_yaml(text: &str) -> Result<Self, ConfigError> {
        let p: Self = serde_norway::from_str(text).map_err(|e| ConfigError::new(e.to_string()))?;
        p.validate()?;
        Ok(p)
    }

    /// The party as its file holds it.
    pub fn to_yaml(&self) -> String {
        serde_norway::to_string(self).expect("a party always writes")
    }

    /// Who the others follow: the named leader, else the first member.
    pub fn lead(&self) -> Option<&str> {
        self.leader
            .as_deref()
            .or_else(|| self.members.first().map(String::as_str))
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if self.schema != 1 {
            return Err(ConfigError::at(
                "schema",
                format!(
                    "schema {} isn't supported (this mudparty reads schema 1)",
                    self.schema
                ),
            ));
        }
        party_file_name(&self.name).map_err(|e| ConfigError::at("name", e))?;
        if self.members.iter().any(|m| m.trim().is_empty()) {
            return Err(ConfigError::at("members", "a member needs a name"));
        }
        for (i, m) in self.members.iter().enumerate() {
            if self.members[..i].iter().any(|n| n.eq_ignore_ascii_case(m)) {
                return Err(ConfigError::at("members", format!("{m} is listed twice")));
            }
        }
        Ok(())
    }
}

/// The file a party of this name is kept in, without `.yaml`: the name in lower case,
/// spaces as `-`. Refused, with why, when the name isn't 1 to 30 letters, digits, spaces,
/// `-` or `_`.
pub fn party_file_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a party needs a name".into());
    }
    if name.chars().count() > NAME_MAX {
        return Err(format!("{name:?} is longer than {NAME_MAX} characters"));
    }
    if let Some(c) = name
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_')))
    {
        return Err(format!(
            "{name:?} has {c:?}: a party's name is letters, digits, spaces, - and _"
        ));
    }
    Ok(name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase())
}

/// Reads `parties/<file>.yaml`.
pub fn load_party(path: &Path) -> Result<Loaded<PartyFile>, ConfigError> {
    let text =
        std::fs::read_to_string(path).map_err(|e| ConfigError::new(e.to_string()).in_file(path))?;
    let value = PartyFile::from_yaml(&text).map_err(|e| e.in_file(path))?;
    Ok(Loaded {
        value,
        rev: revision(text.as_bytes()),
    })
}
