//! The party's money settings (#97, design §15.2): who banks for the party, what each member
//! keeps, and money written as coins.

use mp_config::{Banker, Coins, PartyFile, pick_banker};

#[test]
fn money_is_written_as_coins() {
    for (text, copper) in [
        ("5 gold", 500),
        ("120 silver", 1_200),
        ("2 platinum 50 gold", 25_000),
        ("1 runic", 1_000_000),
        ("7 copper", 7),
        ("120", 120),
        ("0", 0),
        ("3 Gold 4 silver", 340),
    ] {
        assert_eq!(Coins::parse(text), Ok(Coins(copper)), "{text}");
    }
    for bad in [
        "",
        "five gold",
        "5 golds",
        "5 gold 3",
        "gold",
        "-5",
        "5 bananas",
    ] {
        assert!(Coins::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn coins_print_as_the_fewest_coins() {
    assert_eq!(Coins(25_000).to_string(), "2 platinum 50 gold");
    assert_eq!(Coins(1_000_340).to_string(), "1 runic 3 gold 4 silver");
    assert_eq!(Coins(7).to_string(), "7 copper");
    assert_eq!(Coins(0).to_string(), "0");
}

#[test]
fn a_party_file_holds_its_money_settings() {
    let p = PartyFile::from_yaml(
        "schema: 1
name: main
members: [Artemis, Braven, Grond, Tzarst]
money:
  banker: highest_charm
  keep: 0
  banker_keeps: 5 gold
  bank_at: newhaven-bank
",
    )
    .unwrap();
    let m = p.money.as_ref().unwrap();
    assert_eq!(m.banker, Banker::HighestCharm);
    assert_eq!(m.keep, Coins(0));
    assert_eq!(m.banker_keeps, Coins(500));
    assert_eq!(m.bank_at.as_deref(), Some("newhaven-bank"));
    // Written back as it reads, money as coins.
    let again = PartyFile::from_yaml(&p.to_yaml()).unwrap();
    assert_eq!(again, p);
    assert!(
        p.to_yaml().contains("banker_keeps: 5 gold"),
        "{}",
        p.to_yaml()
    );
}

#[test]
fn a_named_banker_and_the_defaults() {
    let p = PartyFile::from_yaml(
        "schema: 1\nname: main\nmembers: [Tzarst, Braven]\nmoney: { banker: Tzarst }\n",
    )
    .unwrap();
    let m = p.money.unwrap();
    assert_eq!(m.banker, Banker::Named("Tzarst".into()));
    assert_eq!(m.keep, Coins(0));
    assert_eq!(m.banker_keeps, Coins(0));
    assert_eq!(m.bank_at, None);
    // No money block: no banker.
    let none = PartyFile::from_yaml("schema: 1\nname: main\nmembers: [Tzarst]\n").unwrap();
    assert_eq!(none.money, None);
}

#[test]
fn money_that_doesn_t_read_is_refused_at_its_field() {
    let e = PartyFile::from_yaml(
        "schema: 1\nname: main\nmembers: [Tzarst]\nmoney: { banker: highest_charm, keep: lots }\n",
    )
    .unwrap_err();
    assert!(e.to_string().contains("keep"), "{e}");
    assert!(e.to_string().contains("lots"), "{e}");
}

#[test]
fn the_banker_is_the_named_member_or_the_most_charming() {
    let members = ["Artemis", "Braven", "Grond", "Tzarst"].map(String::from);
    let charm = |n: &str| match n {
        "Braven" => Some(60),
        "Grond" => Some(75),
        "Tzarst" => Some(75),
        _ => None, // Artemis has no sheet yet: not counted.
    };
    let (who, why) = pick_banker(&Banker::HighestCharm, &members, charm).unwrap();
    assert_eq!(who, "Grond", "ties go to the first listed");
    assert!(why.contains("75"), "{why}");
    let (who, why) = pick_banker(&Banker::Named("Braven".into()), &members, charm).unwrap();
    assert_eq!(who, "Braven");
    assert!(why.contains("named"), "{why}");
    // A banker who isn't a member, or nobody with a sheet: none yet.
    assert_eq!(
        pick_banker(&Banker::Named("Mira".into()), &members, charm),
        None
    );
    assert_eq!(pick_banker(&Banker::HighestCharm, &members, |_| None), None);
}
