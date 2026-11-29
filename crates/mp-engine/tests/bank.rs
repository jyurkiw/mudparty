//! Bank runs (#99, design §15.5): the banker in a bank deposits all above `banker_keeps`,
//! waits while the members give it their coins (#98), deposits again, and so on until a
//! round brings nothing in; then reads its bankbook. The engine alone, fed the game's items.

use std::time::{Duration, Instant};

use mp_engine::{BankRun, BankSettings, Coins};
use mp_parse::{Event, Item};

const QUIET: Duration = Duration::from_secs(3);

fn run() -> BankRun {
    BankRun::new(BankSettings {
        quiet: QUIET,
        retry: Duration::from_secs(10),
    })
}

fn silver(n: u64) -> Coins {
    Coins {
        silver: n,
        ..Coins::default()
    }
}

fn ev(b: &mut BankRun, e: Event, now: Instant) -> Vec<String> {
    b.on_item(&Item::Event(e), now)
}

fn deposited(b: &mut BankRun, now: Instant) -> Vec<String> {
    ev(
        b,
        Event::Deposited {
            coins: "720 silver".into(),
        },
        now,
    )
}

fn got(b: &mut BankRun, n: i64, now: Instant) {
    ev(
        b,
        Event::GotCoins {
            who: "Kaelen".into(),
            amount: n,
            coin: "silver".into(),
        },
        now,
    );
}

#[test]
fn nothing_until_started() {
    let now = Instant::now();
    let mut b = run();
    b.on_inventory(&silver(500), now);
    assert_eq!(b.next(now, true), None);
    assert!(!b.running());
}

#[test]
fn deposits_all_above_the_keep_in_copper() {
    let now = Instant::now();
    let mut b = run();
    b.start(500, now);
    assert!(b.running());
    // The purse first: it may have changed since it was last read.
    assert!(b.take_inventory_due());
    assert_eq!(b.next(now, true), None, "waiting for the inventory");
    b.on_inventory(&silver(720), now);
    // 7,200 copper, 500 kept.
    assert_eq!(b.next(now, true).as_deref(), Some("deposit 6700"));
    assert_eq!(b.next(now, true), None, "one deposit at a time");
    let notes = deposited(&mut b, now);
    assert!(notes.iter().any(|n| n.contains("deposited")), "{notes:?}");
    assert!(
        b.take_inventory_due(),
        "the purse again, so the members see room"
    );
}

#[test]
fn rounds_go_on_while_members_give_and_end_with_the_bankbook() {
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(&silver(720), t);
    assert_eq!(b.next(t, true).as_deref(), Some("deposit 7200"));
    deposited(&mut b, t);
    b.on_inventory(&Coins::default(), t);
    // A member gives; the banker waits for the giving to go quiet.
    let t1 = t + Duration::from_secs(1);
    got(&mut b, 600, t1);
    assert_eq!(
        b.next(t1 + Duration::from_secs(2), true),
        None,
        "still giving"
    );
    // Quiet: the purse again, then the next deposit.
    let t2 = t1 + QUIET;
    assert_eq!(b.next(t2, true), None);
    assert!(b.take_inventory_due());
    b.on_inventory(&silver(600), t2);
    assert_eq!(b.next(t2, true).as_deref(), Some("deposit 6000"));
    deposited(&mut b, t2);
    b.on_inventory(&Coins::default(), t2);
    // Nothing comes this round: the run ends with the bankbook.
    let t3 = t2 + QUIET;
    assert_eq!(b.next(t3, true).as_deref(), Some("bankbook"));
    let notes = ev(&mut b, Event::BankBalance { copper: 13_200 }, t3);
    assert!(notes.iter().any(|n| n.contains("2 deposits")), "{notes:?}");
    assert_eq!(b.balance(), Some(13_200));
    assert!(!b.running());
    assert_eq!(b.next(t3 + QUIET, true), None);
}

#[test]
fn a_banker_with_nothing_still_waits_for_the_members() {
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(&Coins::default(), t);
    assert_eq!(b.next(t, true), None, "nothing to deposit: waiting");
    got(&mut b, 300, t + Duration::from_secs(1));
    let t2 = t + Duration::from_secs(1) + QUIET;
    b.next(t2, true);
    assert!(b.take_inventory_due());
    b.on_inventory(&silver(300), t2);
    assert_eq!(b.next(t2, true).as_deref(), Some("deposit 3000"));
}

#[test]
fn nothing_happens_unless_calm() {
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(&silver(10), t);
    assert_eq!(b.next(t, false), None);
    assert_eq!(b.next(t, true).as_deref(), Some("deposit 100"));
}

#[test]
fn a_deposit_is_at_most_nine_digits() {
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(
        &Coins {
            runic: 2_000,
            ..Coins::default()
        },
        t,
    );
    assert_eq!(b.next(t, true).as_deref(), Some("deposit 999999999"));
}

#[test]
fn not_in_a_bank_ends_the_run() {
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(&silver(10), t);
    b.next(t, true);
    let notes = ev(&mut b, Event::NotInBank, t);
    assert!(
        notes.iter().any(|n| n.contains("not in a bank")),
        "{notes:?}"
    );
    assert!(!b.running());
}

#[test]
fn a_refused_deposit_ends_with_the_bankbook() {
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(&silver(10), t);
    b.next(t, true);
    let notes = ev(&mut b, Event::DepositRefused, t);
    assert!(notes.iter().any(|n| n.contains("refused")), "{notes:?}");
    assert_eq!(b.next(t, true).as_deref(), Some("bankbook"));
}

#[test]
fn an_unanswered_deposit_reads_the_purse_again() {
    // The game says nothing when the purse can't pay: the purse was out of date.
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(&silver(10), t);
    b.next(t, true);
    let late = t + Duration::from_secs(11);
    assert_eq!(b.next(late, true), None);
    assert!(b.take_inventory_due());
    b.on_inventory(&silver(4), late);
    assert_eq!(b.next(late, true).as_deref(), Some("deposit 40"));
}

#[test]
fn starting_again_mid_run_changes_nothing() {
    let t = Instant::now();
    let mut b = run();
    b.start(0, t);
    b.on_inventory(&silver(10), t);
    assert_eq!(b.next(t, true).as_deref(), Some("deposit 100"));
    b.start(0, t);
    assert_eq!(b.next(t, true), None, "the deposit is still out");
}
