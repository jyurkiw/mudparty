//! Picking up coins (#102, design §15.7): coins on the floor where the bot stands are picked
//! up when all is calm, a `get <coin>` for each kind (silvermere takes as many as the
//! character can carry), unless its party's banker is in the room to pick them up.

use std::time::{Duration, Instant};

use mp_engine::Pickup;
use mp_parse::{Event, Item};

fn items(list: &[&str]) -> Item {
    Item::Event(Event::RoomItems {
        items: list.iter().map(|s| (*s).to_owned()).collect(),
    })
}

fn pickup() -> Pickup {
    Pickup::new(Duration::from_secs(5))
}

#[test]
fn each_kind_of_coin_on_the_floor_is_picked_up() {
    let t = Instant::now();
    let mut p = pickup();
    p.on_item(&items(&["3 silver nobles", "12 copper farthings", "torch"]));
    assert_eq!(p.next(t, true, false).as_deref(), Some("get silver"));
    assert_eq!(p.next(t, true, false), None, "one at a time");
    p.on_item(&Item::Event(Event::PickedUpCoins {
        amount: 3,
        coin: "silver nobles".into(),
    }));
    assert_eq!(p.next(t, true, false).as_deref(), Some("get copper"));
    p.on_item(&Item::Event(Event::PickedUpCoins {
        amount: 12,
        coin: "copper farthings".into(),
    }));
    assert_eq!(p.next(t, true, false), None, "the torch isn't coins");
    assert!(p.take_inventory_due(), "the sheet shows the coins");
}

#[test]
fn nothing_while_a_fight_or_a_rest_is_on() {
    let t = Instant::now();
    let mut p = pickup();
    p.on_item(&items(&["1 gold crown"]));
    assert_eq!(p.next(t, false, false), None);
    assert_eq!(p.next(t, true, false).as_deref(), Some("get gold"));
}

#[test]
fn the_banker_in_the_room_picks_them_up_instead() {
    let t = Instant::now();
    let mut p = pickup();
    p.on_item(&items(&["5 gold crowns"]));
    assert_eq!(p.next(t, true, true), None);
}

#[test]
fn coins_already_taken_or_a_new_room_are_let_go() {
    let t = Instant::now();
    let mut p = pickup();
    p.on_item(&items(&["5 gold crowns", "2 silver nobles"]));
    assert_eq!(p.next(t, true, false).as_deref(), Some("get gold"));
    // Someone was quicker.
    p.on_item(&Item::Event(Event::GetNoAny {
        coin: "gold crowns".into(),
    }));
    assert_eq!(p.next(t, true, false).as_deref(), Some("get silver"));
    // An unanswered get is given up after a while.
    assert_eq!(p.next(t + Duration::from_secs(6), true, false), None);
    // A room shown with no coins: nothing left to do.
    p.on_item(&items(&["5 gold crowns"]));
    p.on_item(&Item::Event(Event::ObviousExits));
    p.on_item(&items(&["torch"]));
    assert_eq!(p.next(t + Duration::from_secs(7), true, false), None);
}
