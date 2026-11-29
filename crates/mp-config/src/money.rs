//! The party's money settings (#97, design §15.2): who banks for the party, what each member
//! keeps back, and money written as coins.
//!
//! The coins are silvermere's: a runic is 100 platinum, a platinum 100 gold, a gold 10
//! silver, a silver 10 copper. Money is written as coins (`5 gold`, `2 platinum 50 gold`) or a
//! bare number of copper, and kept as its copper value, as silvermere's bank counts it.

use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Each coin, highest first, with its value in copper.
const COINS: [(&str, u64); 5] = [
    ("runic", 1_000_000),
    ("platinum", 10_000),
    ("gold", 100),
    ("silver", 10),
    ("copper", 1),
];

/// An amount of money, as its value in copper.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Coins(pub u64);

impl Coins {
    /// `5 gold`, `2 platinum 50 gold`, `3 Gold 4 silver`, or a bare number of copper.
    pub fn parse(text: &str) -> Result<Self, String> {
        let t = text.trim();
        let bad = || {
            format!(
                "{t:?} isn't money: write coins (`5 gold`, `2 platinum 50 gold`) or a number of copper"
            )
        };
        if t.is_empty() {
            return Err(bad());
        }
        if let Ok(n) = t.parse::<u64>() {
            return Ok(Self(n));
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        if !words.len().is_multiple_of(2) {
            return Err(bad());
        }
        let mut total: u64 = 0;
        for pair in words.chunks(2) {
            let n: u64 = pair[0].parse().map_err(|_| bad())?;
            let each = COINS
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(pair[1]))
                .map(|(_, v)| *v)
                .ok_or_else(bad)?;
            total = n
                .checked_mul(each)
                .and_then(|v| total.checked_add(v))
                .ok_or_else(|| format!("{t:?} is more money than can be counted"))?;
        }
        Ok(Self(total))
    }
}

impl fmt::Display for Coins {
    /// The fewest coins: `2 platinum 50 gold`; nothing is `0`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            return f.write_str("0");
        }
        let mut left = self.0;
        let mut parts = Vec::new();
        for (name, each) in COINS {
            let n = left / each;
            if n > 0 {
                parts.push(format!("{n} {name}"));
                left -= n * each;
            }
        }
        f.write_str(&parts.join(" "))
    }
}

impl<'de> Deserialize<'de> for Coins {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        coins_at(d, "")
    }
}

/// Coins, an error naming `field` (`keep: "lots" isn't money: …`).
fn coins_at<'de, D: Deserializer<'de>>(d: D, field: &str) -> Result<Coins, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Copper(u64),
        Text(String),
    }
    let at = |why: String| {
        if field.is_empty() {
            why
        } else {
            format!("{field}: {why}")
        }
    };
    match Raw::deserialize(d) {
        Ok(Raw::Copper(n)) => Ok(Coins(n)),
        Ok(Raw::Text(t)) => Coins::parse(&t).map_err(|e| de::Error::custom(at(e))),
        Err(_) => Err(de::Error::custom(at(
            "money is coins (`5 gold`) or a number of copper".into(),
        ))),
    }
}

fn keep_coins<'de, D: Deserializer<'de>>(d: D) -> Result<Coins, D::Error> {
    coins_at(d, "keep")
}

fn banker_keeps_coins<'de, D: Deserializer<'de>>(d: D) -> Result<Coins, D::Error> {
    coins_at(d, "banker_keeps")
}

impl Serialize for Coins {
    /// As coins; nothing as a bare `0`.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0 == 0 {
            s.serialize_u64(0)
        } else {
            s.serialize_str(&self.to_string())
        }
    }
}

impl JsonSchema for Coins {
    fn schema_name() -> Cow<'static, str> {
        "Coins".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Money: coins (`5 gold`, `2 platinum 50 gold`; runic, platinum, gold, silver, copper) or a number of copper.",
            "anyOf": [
                { "type": "integer", "minimum": 0 },
                { "type": "string", "pattern": "^\\s*(\\d+(\\s+(?i:runic|platinum|gold|silver|copper))?\\s*)+$" }
            ]
        })
    }
}

/// Who banks for the party.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Banker {
    /// The member whose status sheet shows the most charm (shop prices go by the buyer's
    /// charm); ties go to the first listed, and a member with no sheet yet isn't counted.
    HighestCharm,
    /// A member, by name.
    Named(String),
}

impl<'de> Deserialize<'de> for Banker {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let s = s.trim();
        if s.is_empty() {
            return Err(de::Error::custom(
                "a banker is a member's name, or highest_charm",
            ));
        }
        Ok(if s == "highest_charm" {
            Self::HighestCharm
        } else {
            Self::Named(s.to_owned())
        })
    }
}

impl Serialize for Banker {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::HighestCharm => s.serialize_str("highest_charm"),
            Self::Named(n) => s.serialize_str(n),
        }
    }
}

impl JsonSchema for Banker {
    fn schema_name() -> Cow<'static, str> {
        "Banker".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A member's name, or highest_charm: the member whose sheet shows the most charm.",
            "type": "string",
            "minLength": 1
        })
    }
}

fn d_banker() -> Banker {
    Banker::HighestCharm
}

/// A party's money settings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Money {
    /// Who holds the party's money, banks it and shops.
    #[serde(default = "d_banker")]
    pub banker: Banker,
    /// What each other member holds back; 0 gives everything to the banker.
    #[serde(default, deserialize_with = "keep_coins")]
    pub keep: Coins,
    /// What the banker carries out of a bank run, to shop with.
    #[serde(default, deserialize_with = "banker_keeps_coins")]
    pub banker_keeps: Coins,
    /// The bank to use, a place; left out, any bank the party is at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_at: Option<String>,
}

/// The party's banker and why: the named member, or the most charming member with a
/// sheet. `charm` gives a member's charm from its sheet, if it has one. None when the named
/// banker isn't a member, or no member has a sheet yet.
pub fn pick_banker(
    banker: &Banker,
    members: &[String],
    charm: impl Fn(&str) -> Option<i64>,
) -> Option<(String, String)> {
    match banker {
        Banker::Named(n) => members
            .iter()
            .find(|m| m.eq_ignore_ascii_case(n))
            .map(|m| (m.clone(), "named in the party file".to_owned())),
        Banker::HighestCharm => {
            let mut best: Option<(&String, i64)> = None;
            for m in members {
                if let Some(c) = charm(m)
                    && best.is_none_or(|(_, b)| c > b)
                {
                    best = Some((m, c));
                }
            }
            best.map(|(m, c)| (m.clone(), format!("the most charm, {c}")))
        }
    }
}
