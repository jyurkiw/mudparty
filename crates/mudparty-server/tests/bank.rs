//! Bank runs (#99, design §15.5), the whole way on the stock world: a party in the Bank of
//! Godfrey holds more coins than its banker can carry. The banker starts a run by itself,
//! deposits, takes the members' coins as they give, deposits again, and ends with the
//! bankbook: every coin on deposit, in more than one round.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Order, Server, compile_places};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

/// The Bank of Godfrey, in the stock world's `sovereign-street`.
const BANK: u32 = 297;

/// Each member carries more silver than the banker can take from both at once.
const SILVER: u32 = 6_000;

fn data_root(dir: &Path, sm: &StockSilvermere) {
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        dir.join("mudparty.toml"),
        format!(
            "schema = 1\nlogoff_timeout = \"10s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.join("characters")).unwrap();
    for name in ["Ermias", "Kaelen", "Mira"] {
        fs::write(
            dir.join(format!("characters/{name}.yaml")),
            format!(
                "schema: 1\nname: {name}\nlogin:\n  account: {name}\nautomation: {{ combat: false, rest: false }}\n"
            ),
        )
        .unwrap();
    }
    fs::write(
        dir.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n  Kaelen: \"kaelen1\"\n  Mira: \"mira1\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("parties")).unwrap();
    fs::write(
        dir.join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Ermias, Kaelen, Mira]\nmoney:\n  banker: Ermias\n",
    )
    .unwrap();
    // The room files say which rooms are banks.
    compile_places(dir, Some("sovereign-street")).unwrap();
}

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let at_bank = |name: &str| StockChar {
        room: BANK,
        ..StockChar::new(name, "Warrior")
    };
    let mut kaelen = at_bank("Kaelen");
    kaelen.silver = SILVER;
    let mut mira = at_bank("Mira");
    mira.silver = SILVER;
    let sm = StockSilvermere::start(&[at_bank("Ermias"), kaelen, mira], false)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();
    (sm, dir, server)
}

fn card(server: &Server, name: &str) -> Card {
    server.party().into_iter().find(|c| c.name == name).unwrap()
}

fn coins(server: &Server, name: &str) -> Option<u64> {
    card(server, name).sheet.coins_value
}

async fn eventually(what: &str, ok: impl Fn() -> bool, show: impl Fn() -> String) {
    let deadline = Instant::now() + WAIT * 3;
    while !ok() {
        assert!(Instant::now() < deadline, "never: {what}\n{}", show());
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn in_game(rx: &mut broadcast::Receiver<BotEvent>, names: &[&str]) {
    let mut left: Vec<&str> = names.to_vec();
    let deadline = Instant::now() + WAIT * 2;
    while !left.is_empty() {
        let wait = deadline.saturating_duration_since(Instant::now());
        let e = timeout(wait, rx.recv())
            .await
            .unwrap_or_else(|_| panic!("never in the game: {left:?}"))
            .unwrap();
        if let BotEvent::Session {
            name,
            report: Report::State(SessionState::InGame),
        } = &e
        {
            left.retain(|n| n != name);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bank_run_deposits_everything_in_several_rounds() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    for name in ["Ermias", "Kaelen", "Mira"] {
        server.start_bot(name).unwrap();
    }
    in_game(&mut rx, &["Ermias", "Kaelen", "Mira"]).await;
    let show = || {
        ["Ermias", "Kaelen", "Mira"]
            .iter()
            .map(|n| {
                let c = card(&server, n);
                format!(
                    "{n}: coins {:?} room {:?} banked {:?} events {:?}",
                    c.sheet.coins_value, c.sheet.coins_room, c.sheet.banked, c.events
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    // The banker started in a bank with members holding coins: a run, by itself.
    eventually(
        "the bank run done",
        || {
            card(&server, "Ermias")
                .events
                .iter()
                .any(|e| e.starts_with("bank run done"))
        },
        show,
    )
    .await;
    // More than one round: the card keeps only its last few lines, so the count comes from
    // the run's own last word, `bank run done: 2 deposits, ...`.
    let done = card(&server, "Ermias")
        .events
        .into_iter()
        .find(|e| e.starts_with("bank run done"))
        .unwrap();
    let deposits: u32 = done
        .split_whitespace()
        .nth(3)
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{done}"));
    assert!(deposits >= 2, "more than one round: {done}");
    // Everything is on deposit: the members hold nothing, and the bank holds their silver.
    eventually(
        "the members' coins all gone",
        || coins(&server, "Kaelen") == Some(0) && coins(&server, "Mira") == Some(0),
        show,
    )
    .await;
    let banked = card(&server, "Ermias")
        .sheet
        .banked
        .expect("the bankbook read");
    assert!(
        banked >= u64::from(SILVER) * 2 * 10,
        "all of it on deposit: {banked}"
    );
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_banker_takes_the_bank_run_order() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    server.start_bot("Kaelen").unwrap();
    in_game(&mut rx, &["Kaelen"]).await;
    let refused = server.order("Kaelen", Order::BankRun).unwrap_err();
    assert!(refused.contains("banker"), "{refused}");
    server.shutdown().await;
    sm.stop().await.unwrap();
}
