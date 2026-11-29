//! The spells sheet (#10, design §6.9) on the stock world: a bot reads `spells` once after
//! logging in, and its card shows what it knows; a class with none shows an empty list.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Server};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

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
    for name in ["Kasimir", "Braven"] {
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
        "accounts:\n  Kasimir: \"kasimir1\"\n  Braven: \"braven1\"\n",
    )
    .unwrap();
}

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let sm = StockSilvermere::start(
        &[
            StockChar::new("Kasimir", "Mage").knows(&["mmis"]),
            StockChar::new("Braven", "Warrior"),
        ],
        false,
    )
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

async fn eventually(server: &Server, what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT * 2;
    while !ok() {
        if Instant::now() >= deadline {
            let k = card(server, "Kasimir");
            let b = card(server, "Braven");
            panic!(
                "never: {what}\nKasimir: {:?} {:?}\nBraven: {:?} {:?}",
                k.sheet.spells, k.events, b.sheet.spells, b.events
            );
        }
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
async fn a_bot_reads_its_spells_after_logging_in() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    server.start_bot("Kasimir").unwrap();
    server.start_bot("Braven").unwrap();
    in_game(&mut rx, &["Kasimir", "Braven"]).await;
    eventually(&server, "Kasimir's magic missile", || {
        card(&server, "Kasimir").sheet.spells.is_some_and(|l| {
            l.iter()
                .any(|s| s.short == "mmis" && s.name == "magic missile")
        })
    })
    .await;
    eventually(&server, "Braven's none", || {
        card(&server, "Braven")
            .sheet
            .spells
            .is_some_and(|l| l.is_empty())
    })
    .await;
    // Once a link: a later sheet read doesn't ask again.
    let spells_sent = |n: &str| {
        card(&server, n)
            .events
            .iter()
            .filter(|e| *e == "> spells")
            .count()
    };
    assert_eq!(spells_sent("Kasimir"), 1);
    server.shutdown().await;
    sm.stop().await.unwrap();
}
