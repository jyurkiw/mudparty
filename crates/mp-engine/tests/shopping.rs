//! The banker's shopping (#100, design §15.6): in a shop, it reads the `list`, buys each
//! member's wanted gear the shop sells, cheapest first, at its own (charm's) price, and gives
//! each item to its owner when the owner is in the room, holding it until they meet when
//! not. The engine alone, fed the game's items.

use std::time::{Duration, Instant};

use mp_engine::{Purchase, ShopSettings, Shopper};
use mp_parse::{Event, Item, Rest, Vitals};

fn shopper() -> Shopper {
    Shopper::new(ShopSettings {
        name: "Ermias".into(),
        retry: Duration::from_secs(10),
        look_every: Duration::from_secs(20),
    })
}

fn want(item: &str, owner: &str) -> Purchase {
    Purchase {
        item: item.into(),
        owner: owner.into(),
    }
}

fn ev(s: &mut Shopper, e: Event, now: Instant) -> Vec<String> {
    s.on_item(&Item::Event(e), now)
}

fn prompt(s: &mut Shopper, now: Instant) {
    s.on_item(
        &Item::Prompt(Vitals {
            hp: 30,
            max_hp: Some(30),
            mp: None,
            max_mp: None,
            rest: Rest::Standing,
        }),
        now,
    );
}

fn row(s: &mut Shopper, name: &str, price: Option<i64>, coin: &str, now: Instant) {
    ev(
        s,
        Event::ShopRow {
            name: name.into(),
            price,
            coin: price.map(|_| coin.into()),
            flag: None,
        },
        now,
    );
}

fn here(s: &mut Shopper, names: &[&str], now: Instant) {
    ev(
        s,
        Event::AlsoHere {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        },
        now,
    );
}

/// A shop selling a club for 3 silver and a padded vest for 2 gold, and a torch for free.
fn listed(s: &mut Shopper, now: Instant) {
    row(s, "padded vest", Some(2), "gold", now);
    row(s, "club", Some(3), "silver", now);
    row(s, "torch", None, "", now);
    prompt(s, now);
}

#[test]
fn it_reads_the_list_then_buys_cheapest_first() {
    let t = Instant::now();
    let mut s = shopper();
    here(&mut s, &["Kaelen", "Mira"], t);
    s.start(vec![want("padded vest", "Kaelen"), want("club", "Mira")], t);
    assert_eq!(s.next(t, true).as_deref(), Some("list"));
    assert_eq!(s.next(t, true), None, "waiting for the list");
    listed(&mut s, t);
    assert_eq!(s.prices().get("club"), Some(&30), "3 silver, in copper");
    assert_eq!(s.prices().get("padded vest"), Some(&200));
    assert_eq!(s.prices().get("torch"), Some(&0));
    // The club (30 copper) before the vest (200).
    assert_eq!(s.next(t, true).as_deref(), Some("buy club"));
    assert_eq!(s.next(t, true), None, "one line at a time");
    ev(
        &mut s,
        Event::Bought {
            item: "club".into(),
        },
        t,
    );
    assert_eq!(s.next(t, true).as_deref(), Some("give club to Mira"));
    let notes = ev(
        &mut s,
        Event::GaveItem {
            item: "club".into(),
            who: "Mira".into(),
        },
        t,
    );
    assert!(
        notes.iter().any(|n| n.contains("gave Mira club")),
        "{notes:?}"
    );
    assert_eq!(s.take_handed(), vec![want("club", "Mira")]);
    assert_eq!(s.next(t, true).as_deref(), Some("buy padded vest"));
    ev(
        &mut s,
        Event::Bought {
            item: "padded vest".into(),
        },
        t,
    );
    assert_eq!(
        s.next(t, true).as_deref(),
        Some("give padded vest to Kaelen")
    );
    ev(
        &mut s,
        Event::GaveItem {
            item: "padded vest".into(),
            who: "Kaelen".into(),
        },
        t,
    );
    assert_eq!(s.next(t, true), None, "all bought");
    assert!(!s.shopping());
}

#[test]
fn what_the_shop_doesn_t_list_isn_t_bought() {
    let t = Instant::now();
    let mut s = shopper();
    s.start(
        vec![want("long sword", "Kaelen"), want("club", "Kaelen")],
        t,
    );
    s.next(t, true);
    listed(&mut s, t);
    assert_eq!(s.next(t, true).as_deref(), Some("buy club"));
}

#[test]
fn the_banker_s_own_gear_is_handed_to_itself() {
    let t = Instant::now();
    let mut s = shopper();
    s.start(vec![want("club", "Ermias")], t);
    s.next(t, true);
    listed(&mut s, t);
    assert_eq!(s.next(t, true).as_deref(), Some("buy club"));
    ev(
        &mut s,
        Event::Bought {
            item: "club".into(),
        },
        t,
    );
    assert_eq!(
        s.take_handed(),
        vec![want("club", "Ermias")],
        "no give needed"
    );
    assert_eq!(s.next(t, true), None);
}

#[test]
fn an_owner_not_here_has_its_item_held_until_they_meet() {
    let t = Instant::now();
    let mut s = shopper();
    here(&mut s, &["Mira"], t);
    s.start(vec![want("club", "Kaelen")], t);
    s.next(t, true);
    listed(&mut s, t);
    s.next(t, true);
    let notes = ev(
        &mut s,
        Event::Bought {
            item: "club".into(),
        },
        t,
    );
    assert!(
        notes.iter().any(|n| n.contains("holding club for Kaelen")),
        "{notes:?}"
    );
    // Not seen yet: a bare Enter redraws the room, once now and then.
    assert_eq!(s.next(t, true).as_deref(), Some(""));
    assert_eq!(s.next(t + Duration::from_secs(5), true), None);
    assert_eq!(
        s.next(t + Duration::from_secs(21), true).as_deref(),
        Some("")
    );
    assert_eq!(s.held(), vec![want("club", "Kaelen")]);
    // Kaelen walks in.
    prompt(&mut s, t);
    here(&mut s, &["Kaelen"], t);
    assert_eq!(s.next(t, true).as_deref(), Some("give club to Kaelen"));
    ev(
        &mut s,
        Event::GaveItem {
            item: "club".into(),
            who: "Kaelen".into(),
        },
        t,
    );
    assert!(s.held().is_empty());
}

#[test]
fn an_owner_that_can_t_carry_it_leaves_it_held() {
    let t = Instant::now();
    let mut s = shopper();
    here(&mut s, &["Kaelen"], t);
    s.start(vec![want("club", "Kaelen")], t);
    s.next(t, true);
    listed(&mut s, t);
    s.next(t, true);
    ev(
        &mut s,
        Event::Bought {
            item: "club".into(),
        },
        t,
    );
    s.next(t, true);
    let notes = ev(
        &mut s,
        Event::CannotAccept {
            who: "Kaelen".into(),
        },
        t,
    );
    assert!(notes.iter().any(|n| n.contains("can't carry")), "{notes:?}");
    assert_eq!(s.held(), vec![want("club", "Kaelen")]);
    assert_eq!(
        s.next(t + Duration::from_secs(1), true),
        None,
        "not again at once"
    );
}

#[test]
fn what_it_can_t_afford_is_said_with_its_price() {
    let t = Instant::now();
    let mut s = shopper();
    here(&mut s, &["Kaelen"], t);
    s.start(
        vec![want("padded vest", "Kaelen"), want("club", "Kaelen")],
        t,
    );
    s.next(t, true);
    listed(&mut s, t);
    assert_eq!(s.next(t, true).as_deref(), Some("buy club"));
    let notes = ev(
        &mut s,
        Event::CannotAfford {
            item: "club".into(),
        },
        t,
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("can't afford club") && n.contains("30 copper")),
        "{notes:?}"
    );
    // Cheapest first, so nothing dearer is tried.
    assert_eq!(s.next(t, true), None);
    assert!(!s.shopping());
}

#[test]
fn nothing_happens_unless_calm() {
    let t = Instant::now();
    let mut s = shopper();
    s.start(vec![want("club", "Ermias")], t);
    assert_eq!(s.next(t, false), None);
    assert_eq!(s.next(t, true).as_deref(), Some("list"));
}

#[test]
fn an_unanswered_buy_is_given_up() {
    let t = Instant::now();
    let mut s = shopper();
    s.start(vec![want("club", "Ermias"), want("torch", "Ermias")], t);
    s.next(t, true);
    listed(&mut s, t);
    assert_eq!(s.next(t, true).as_deref(), Some("buy torch"), "free first");
    assert_eq!(
        s.next(t + Duration::from_secs(11), true).as_deref(),
        Some("buy club")
    );
}

#[test]
fn it_sells_before_it_buys_so_the_money_is_there() {
    let t = Instant::now();
    let mut s = shopper();
    s.sell(vec!["rusty dagger".into()], t);
    s.start(vec![want("club", "Ermias")], t);
    assert_eq!(s.next(t, true).as_deref(), Some("sell rusty dagger"));
    assert_eq!(s.next(t, true), None, "one line at a time");
    let notes = ev(
        &mut s,
        Event::Sold {
            item: "rusty dagger".into(),
            n: 12,
        },
        t,
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("sold rusty dagger for 12 copper")),
        "{notes:?}"
    );
    assert_eq!(s.take_sold(), vec!["rusty dagger".to_owned()]);
    assert_eq!(s.next(t, true).as_deref(), Some("list"));
}

#[test]
fn a_refused_sale_is_said_and_done_with() {
    let t = Instant::now();
    let mut s = shopper();
    s.sell(vec!["club".into(), "torch".into()], t);
    assert_eq!(s.next(t, true).as_deref(), Some("sell club"));
    let notes = ev(
        &mut s,
        Event::SellRefused {
            text: "You cannot sell club here.".into(),
        },
        t,
    );
    assert!(
        notes.iter().any(|n| n.contains("not selling club")),
        "{notes:?}"
    );
    assert_eq!(
        s.take_sold(),
        vec!["club".to_owned()],
        "off the list either way"
    );
    assert_eq!(s.next(t, true).as_deref(), Some("sell torch"));
    // An unanswered sale is given up too.
    assert_eq!(s.next(t + Duration::from_secs(11), true), None);
    assert_eq!(s.take_sold(), vec!["torch".to_owned()]);
}
