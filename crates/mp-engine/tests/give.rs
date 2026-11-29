//! Giving coins to the banker (#98, design §15.4): what a member gives, when, and when it
//! stops. The engine alone, fed the game's items and the server's word on the banker.

use std::time::{Duration, Instant};

use mp_engine::{Coins, GiveSettings, Giver};
use mp_parse::{Event, Item, Rest, Vitals};

fn giver(keep: u64) -> Giver {
    let mut g = Giver::new(GiveSettings {
        name: "Kaelen".into(),
        retry: Duration::from_secs(10),
        look_every: Duration::from_secs(20),
    });
    g.set_banker(Some("Ermias".into()), keep, Some(10_000));
    g
}

fn coins(runic: u64, platinum: u64, gold: u64, silver: u64, copper: u64) -> Coins {
    Coins {
        runic,
        platinum,
        gold,
        silver,
        copper,
    }
}

fn here(g: &mut Giver, names: &[&str]) {
    g.on_item(&Item::Event(Event::AlsoHere {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
    }));
}

fn prompt(g: &mut Giver) {
    g.on_item(&Item::Prompt(Vitals {
        hp: 30,
        max_hp: Some(30),
        mp: None,
        max_mp: None,
        rest: Rest::Standing,
    }));
}

/// The next give, if any: a look (a bare Enter) isn't one.
fn give(g: &mut Giver, now: Instant) -> Option<String> {
    g.next(now, true).filter(|c| !c.is_empty())
}

fn gave(g: &mut Giver, amount: i64, coin: &str) -> Vec<String> {
    g.on_item(&Item::Event(Event::GaveCoins {
        who: "Ermias".into(),
        amount,
        coin: coin.into(),
    }))
}

#[test]
fn highest_coin_first_and_nothing_until_the_banker_is_here() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 3, 40, 7));
    assert_eq!(
        g.next(now, true).as_deref(),
        Some(""),
        "the banker hasn't been seen: a look for it"
    );
    here(&mut g, &["Ermias", "giant rat"]);
    assert_eq!(g.next(now, true).as_deref(), Some("give 3 gold to Ermias"));
    // One give at a time, until the game says what went.
    assert_eq!(g.next(now, true), None);
    gave(&mut g, 3, "gold");
    assert_eq!(
        g.next(now, true).as_deref(),
        Some("give 40 silver to Ermias")
    );
    gave(&mut g, 40, "silver");
    assert_eq!(
        g.next(now, true).as_deref(),
        Some("give 7 copper to Ermias")
    );
    gave(&mut g, 7, "copper");
    assert_eq!(g.next(now, true), None, "nothing left");
}

#[test]
fn only_what_s_above_keep_is_given() {
    let now = Instant::now();
    // 5 gold kept out of 3 platinum 12 gold 9 silver (31,290 copper).
    let mut g = giver(500);
    g.on_inventory(&coins(0, 3, 12, 9, 0));
    here(&mut g, &["Ermias"]);
    assert_eq!(
        g.next(now, true).as_deref(),
        Some("give 3 platinum to Ermias")
    );
    gave(&mut g, 3, "platinum");
    // 1,290 copper left: 7 gold (700) keeps 590, above 500.
    assert_eq!(g.next(now, true).as_deref(), Some("give 7 gold to Ermias"));
    gave(&mut g, 7, "gold");
    // 590 left, 90 above the keep: 9 silver.
    assert_eq!(
        g.next(now, true).as_deref(),
        Some("give 9 silver to Ermias")
    );
    gave(&mut g, 9, "silver");
    assert_eq!(g.next(now, true), None, "500 left: just the keep");
}

#[test]
fn a_give_is_at_most_32767() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 0, 0, 50_000));
    here(&mut g, &["Ermias"]);
    assert_eq!(
        g.next(now, true).as_deref(),
        Some("give 32767 copper to Ermias")
    );
}

#[test]
fn nothing_is_given_while_anyone_fights_or_the_member_rests() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 1, 0, 0));
    here(&mut g, &["Ermias"]);
    assert_eq!(
        g.next(now, false),
        None,
        "not calm: a fight, a rest, a walk"
    );
    assert!(g.next(now, true).is_some());
}

#[test]
fn a_banker_who_leaves_is_given_nothing() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 1, 0, 0));
    here(&mut g, &["Ermias"]);
    g.on_item(&Item::Event(Event::Left {
        who: "Ermias".into(),
    }));
    assert_eq!(give(&mut g, now), None);
    // Seen again in the next room display.
    prompt(&mut g);
    here(&mut g, &["Ermias"]);
    assert!(g.next(now, true).is_some());
}

#[test]
fn a_full_banker_stops_the_giving_until_it_has_room() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 0, 900, 0));
    here(&mut g, &["Ermias"]);
    assert!(g.next(now, true).is_some());
    // The game gave what the banker could carry: 300 of 900.
    let notes = gave(&mut g, 300, "silver");
    assert!(notes.iter().any(|n| n.contains("300 silver")), "{notes:?}");
    // The rest: 0 went, so the banker is full.
    assert!(g.next(now, true).is_some());
    let notes = gave(&mut g, 0, "silver");
    assert!(notes.iter().any(|n| n.contains("full")), "{notes:?}");
    assert_eq!(g.next(now + Duration::from_secs(60), true), None);
    // A sheet read before the last coins came still shows some room: not room again.
    g.set_banker(Some("Ermias".into()), 0, Some(1_200));
    assert_eq!(
        g.next(now + Duration::from_secs(60), true),
        None,
        "stale room"
    );
    // The sheet shows it full, then a bank run gives it room again.
    g.set_banker(Some("Ermias".into()), 0, Some(0));
    assert_eq!(g.next(now + Duration::from_secs(60), true), None);
    g.set_banker(Some("Ermias".into()), 0, Some(5_000));
    assert_eq!(
        g.next(now, true).as_deref(),
        Some("give 600 silver to Ermias")
    );
    // Or says it's full before anyone tries.
    g.set_banker(Some("Ermias".into()), 0, Some(0));
    assert_eq!(g.next(now + Duration::from_secs(60), true), None);
}

#[test]
fn a_refusal_stops_the_giving_until_something_changes() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 1, 0, 0));
    here(&mut g, &["Ermias"]);
    assert!(g.next(now, true).is_some());
    let notes = g.on_item(&Item::Event(Event::RefusesOffer {
        who: "Ermias".into(),
    }));
    assert!(notes.iter().any(|n| n.contains("refuses")), "{notes:?}");
    assert_eq!(g.next(now + Duration::from_secs(60), true), None);
    // The banker's room changing isn't something changing.
    g.set_banker(Some("Ermias".into()), 0, Some(9_000));
    assert_eq!(
        g.next(now + Duration::from_secs(60), true),
        None,
        "still refused"
    );
    // The banker gone and back (it logged off, or the file changed): tried again.
    g.set_banker(None, 0, None);
    g.set_banker(Some("Ermias".into()), 0, Some(10_000));
    assert!(g.next(now, true).is_some());
    // `Why would you want to give to that?`: not here after all.
    g.on_item(&Item::Event(Event::GiveToWhat));
    assert_eq!(give(&mut g, now + Duration::from_secs(60)), None);
}

#[test]
fn an_unanswered_give_is_sent_again_after_a_while() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 1, 0, 0));
    here(&mut g, &["Ermias"]);
    assert!(g.next(now, true).is_some());
    assert_eq!(g.next(now + Duration::from_secs(5), true), None);
    assert!(g.next(now + Duration::from_secs(11), true).is_some());
}

#[test]
fn no_banker_or_being_the_banker_gives_nothing() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 1, 0, 0));
    here(&mut g, &["Ermias"]);
    g.set_banker(None, 0, None);
    assert_eq!(g.next(now, true), None);
    g.set_banker(Some("Kaelen".into()), 0, Some(100));
    assert_eq!(g.next(now, true), None, "the banker doesn't give to itself");
}

#[test]
fn holding_coins_without_seeing_the_banker_looks_now_and_then() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 1, 0, 0));
    assert_eq!(
        g.next(now, true).as_deref(),
        Some(""),
        "a bare Enter redraws the room"
    );
    assert_eq!(g.next(now + Duration::from_secs(5), true), None);
    assert_eq!(
        g.next(now + Duration::from_secs(21), true).as_deref(),
        Some("")
    );
    // Nothing to give: no looking.
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 0, 0, 0));
    assert_eq!(g.next(now, true), None);
}

#[test]
fn coins_given_or_got_ask_for_the_inventory_again() {
    let now = Instant::now();
    let mut g = giver(0);
    g.on_inventory(&coins(0, 0, 1, 0, 0));
    here(&mut g, &["Ermias"]);
    g.next(now, true);
    gave(&mut g, 1, "gold");
    assert!(g.take_inventory_due(), "the sheet shows the coins gone");
    assert!(!g.take_inventory_due(), "once");
    g.on_item(&Item::Event(Event::GotCoins {
        who: "Braven".into(),
        amount: 9,
        coin: "silver".into(),
    }));
    assert!(g.take_inventory_due(), "and coins that came");
}
