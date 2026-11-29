//! A card's HP and MP maximum when the prompt doesn't show one (#96): taken from the
//! character sheet (`st`) when it has been read, and marked as from the sheet; left unknown
//! otherwise, never guessed. The prompt's own maximum always wins.

use mudparty_server::view::{CardVitals, fill_max};

fn vitals(max_hp: Option<i32>, mp: Option<i32>, max_mp: Option<i32>) -> CardVitals {
    CardVitals {
        hp: 32,
        max_hp,
        mp,
        max_mp,
        rest: "standing",
        max_from: None,
    }
}

#[test]
fn the_sheet_fills_a_maximum_the_prompt_lacks() {
    let mut v = vitals(None, Some(6), None);
    fill_max(&mut v, Some(39), Some(10));
    assert_eq!(v.max_hp, Some(39));
    assert_eq!(v.max_mp, Some(10));
    assert_eq!(v.max_from, Some("sheet"));
}

#[test]
fn the_prompt_s_maximum_wins() {
    let mut v = vitals(Some(40), Some(6), Some(12));
    fill_max(&mut v, Some(39), Some(10));
    assert_eq!(v.max_hp, Some(40));
    assert_eq!(v.max_mp, Some(12));
    assert_eq!(v.max_from, None);
}

#[test]
fn with_no_sheet_the_maximum_stays_unknown() {
    let mut v = vitals(None, None, None);
    fill_max(&mut v, None, None);
    assert_eq!(v.max_hp, None);
    assert_eq!(v.max_from, None);
    // No MP on the prompt: the sheet's maximum isn't a bar to draw.
    let mut v = vitals(Some(40), None, None);
    fill_max(&mut v, Some(40), Some(10));
    assert_eq!(v.max_mp, None);
}
