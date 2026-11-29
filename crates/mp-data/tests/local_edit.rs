//! Editing an area's local places file from the map (#158): saving a room as a named place,
//! and avoiding a room. The file is the one people write by hand, so a change keeps every
//! other line, comments included.

use mp_data::places::{add_alias, toggle_avoid};

const HAND: &str = "# Names of our own for Newhaven.
schema: 1
area: newhaven
aliases:
  # The arena where we camp.
  arena: arena-2150
  road: narrow-road-2146
";

#[test]
fn an_alias_is_added_under_aliases_keeping_the_comments() {
    let out = add_alias(HAND, "newhaven", "shop", "weapons-shop").unwrap();
    assert!(out.contains("# Names of our own for Newhaven."));
    assert!(out.contains("  # The arena where we camp.\n  arena: arena-2150\n"));
    assert!(out.contains("\n  shop: weapons-shop\n"), "{out}");
    // It reads back.
    let v: serde_norway::Value = serde_norway::from_str(&out).unwrap();
    assert_eq!(v["aliases"]["shop"].as_str(), Some("weapons-shop"));
    assert_eq!(v["aliases"]["arena"].as_str(), Some("arena-2150"));
}

#[test]
fn saving_a_name_again_moves_it() {
    let out = add_alias(HAND, "newhaven", "arena", "arena-2155").unwrap();
    let v: serde_norway::Value = serde_norway::from_str(&out).unwrap();
    assert_eq!(v["aliases"]["arena"].as_str(), Some("arena-2155"));
    assert_eq!(out.matches("arena:").count(), 1, "{out}");
}

#[test]
fn a_file_with_no_aliases_or_no_file_gets_them() {
    let out = add_alias(
        "schema: 1\narea: newhaven\n",
        "newhaven",
        "shop",
        "weapons-shop",
    )
    .unwrap();
    let v: serde_norway::Value = serde_norway::from_str(&out).unwrap();
    assert_eq!(v["aliases"]["shop"].as_str(), Some("weapons-shop"));
    let out = add_alias("", "newhaven", "shop", "weapons-shop").unwrap();
    let v: serde_norway::Value = serde_norway::from_str(&out).unwrap();
    assert_eq!(v["schema"].as_u64(), Some(1));
    assert_eq!(v["area"].as_str(), Some("newhaven"));
    assert_eq!(v["aliases"]["shop"].as_str(), Some("weapons-shop"));
}

#[test]
fn an_alias_name_must_be_a_plain_word() {
    assert!(add_alias(HAND, "newhaven", "my shop", "weapons-shop").is_err());
    assert!(add_alias(HAND, "newhaven", "shop:", "weapons-shop").is_err());
    assert!(add_alias(HAND, "newhaven", "", "weapons-shop").is_err());
}

#[test]
fn avoiding_a_room_adds_it_and_avoiding_it_again_takes_it_off() {
    let (out, on) = toggle_avoid(HAND, "newhaven", "armour-shop").unwrap();
    assert!(on);
    assert!(out.contains("# The arena where we camp."));
    let v: serde_norway::Value = serde_norway::from_str(&out).unwrap();
    assert_eq!(v["avoid"][0].as_str(), Some("armour-shop"));
    let (out, on) = toggle_avoid(&out, "newhaven", "general-store").unwrap();
    assert!(on);
    let (out, on) = toggle_avoid(&out, "newhaven", "armour-shop").unwrap();
    assert!(!on);
    let v: serde_norway::Value = serde_norway::from_str(&out).unwrap();
    let list: Vec<&str> = v["avoid"]
        .as_sequence()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str())
        .collect();
    assert_eq!(list, vec!["general-store"]);
    assert!(out.contains("aliases:\n"), "the aliases kept: {out}");
}
