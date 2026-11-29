//! A card's mode reads the prompt (#104): a bot resting shows `resting` whether its rest
//! engine started the rest or a `rest` was typed by hand, `meditating` for a meditation, and
//! `idle` again once the prompt says it's standing. A fight still comes first. The card's
//! own reading, then the whole way on the stock world.

use std::fs;
use std::sync::Arc;

use mp_config::{Automation, CharacterConfig};
use mp_engine::{Report, SessionState};
use mp_parse::{Rest, Vitals};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Order, Server};
use tokio::time::{Instant, timeout};

fn in_game() -> Card {
    let c =
        CharacterConfig::from_yaml("schema: 1\nname: Ermias\nlogin:\n  account: Ermias\n").unwrap();
    let mut card = Card::new(&c, false);
    card.started(Automation::default(), false);
    card.report(&Report::State(SessionState::InGame), |_, _| None);
    card
}

fn prompt(card: &mut Card, rest: Rest) {
    let v = Vitals {
        hp: 30,
        max_hp: Some(40),
        mp: None,
        max_mp: None,
        rest,
    };
    card.report(&Report::Vitals(v), |_, _| None);
}

#[test]
fn the_prompt_says_resting_or_meditating_and_the_mode_follows() {
    let mut card = in_game();
    assert_eq!(card.mode, "idle");
    prompt(&mut card, Rest::Resting);
    assert_eq!(card.mode, "resting", "a rest the engine didn't start");
    prompt(&mut card, Rest::Meditating);
    assert_eq!(card.mode, "meditating");
    prompt(&mut card, Rest::Standing);
    assert_eq!(card.mode, "idle", "standing again");
}

#[test]
fn the_rest_engine_s_rest_shows_and_a_fight_comes_first() {
    let mut card = in_game();
    card.report(&Report::Resting(true), |_, _| None);
    assert_eq!(card.mode, "resting");
    prompt(&mut card, Rest::Resting);
    card.report(
        &Report::Fight {
            target: Some("giant rat".into()),
            tier: Some("melee".into()),
        },
        |_, _| None,
    );
    assert_eq!(card.mode, "fighting");
}

/// The whole way: `rest` typed on the page's command line, read back off the prompt's `%r`.
#[tokio::test(flavor = "multi_thread")]
async fn a_rest_typed_by_hand_shows_on_the_card() {
    let sm = StockSilvermere::start(&[StockChar::new("Ermias", "Warrior")], false)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        dir.path().join("mudparty.toml"),
        format!(
            "schema = 1\nlogoff_timeout = \"10s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("characters")).unwrap();
    // No rest settings: the engine starts no rest of its own.
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nclass: Warrior\nlogin:\n  account: Ermias\nautomation: { rest: false }\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n",
    )
    .unwrap();
    let server: Arc<Server> = Server::start(dir.path()).await.unwrap();
    let mut rx = server.subscribe();
    server.start_bot("Ermias").unwrap();
    loop {
        let e = timeout(WAIT, rx.recv()).await.unwrap().unwrap();
        if e == (BotEvent::Session {
            name: "Ermias".into(),
            report: Report::State(SessionState::InGame),
        }) {
            break;
        }
    }
    server
        .order(
            "Ermias",
            Order::Command {
                text: "rest".into(),
            },
        )
        .unwrap();
    let card = || {
        server
            .party()
            .into_iter()
            .find(|c| c.name == "Ermias")
            .unwrap()
    };
    let deadline = Instant::now() + WAIT;
    while card().mode != "resting" {
        assert!(
            Instant::now() < deadline,
            "the card never said resting: {:?}",
            card().mode
        );
        let _ = timeout(std::time::Duration::from_millis(200), rx.recv()).await;
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}
