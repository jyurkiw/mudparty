//! Logging characters in from the Characters page (#131, design §17): nobody logs in by
//! themselves, the cards say who can log in and who is in play, and a bot that went offline
//! by itself stays on Status, with why, until it's dismissed. On the stock world.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Order, Server};
use tokio::sync::broadcast;
use tokio::time::timeout;

/// Ermias can log in and has `autostart: true`; Kade's password is wrong; Mira has none;
/// Raijin is the main character, played in MudPlay.
fn data_root(dir: &Path, sm: &StockSilvermere) {
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        dir.join("mudparty.toml"),
        format!(
            "schema = 1\nmain_character = \"Raijin\"\nlogoff_timeout = \"10s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.join("characters")).unwrap();
    for (name, extra) in [("Ermias", "autostart: true\n"), ("Kade", ""), ("Mira", "")] {
        fs::write(
            dir.join(format!("characters/{name}.yaml")),
            format!("schema: 1\nname: {name}\n{extra}login:\n  account: {name}\n"),
        )
        .unwrap();
    }
    fs::write(
        dir.join("characters/Raijin.yaml"),
        "schema: 1\nname: Raijin\n",
    )
    .unwrap();
    fs::write(
        dir.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n  Kade: \"not-kades\"\n",
    )
    .unwrap();
}

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let sm = StockSilvermere::start(
        &[
            StockChar::new("Ermias", "Warrior"),
            StockChar::new("Kade", "Warrior"),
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

async fn until(rx: &mut broadcast::Receiver<BotEvent>, want: impl Fn(&BotEvent) -> bool) {
    loop {
        let e = timeout(WAIT, rx.recv())
            .await
            .expect("the event came in time")
            .expect("events flow");
        if want(&e) {
            return;
        }
    }
}

fn state(name: &'static str, s: SessionState) -> impl Fn(&BotEvent) -> bool {
    move |e| {
        *e == BotEvent::Session {
            name: name.into(),
            report: Report::State(s.clone()),
        }
    }
}

fn offline(name: &'static str) -> impl Fn(&BotEvent) -> bool {
    move |e| matches!(e, BotEvent::Session { name: n, report: Report::State(SessionState::Offline(_)) } if n == name)
}

// `autostart` is still read, but the server waits for the user.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_logs_in_until_told() {
    let (sm, _dir, server) = server().await;
    assert!(server.running().is_empty());
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(server.running().is_empty(), "{:?}", server.running());
    assert!(!card(&server, "Ermias").in_play);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_says_who_can_log_in() {
    let (sm, _dir, server) = server().await;
    assert!(card(&server, "Ermias").can_log_in);
    assert!(
        card(&server, "Kade").can_log_in,
        "a password is set, right or not"
    );
    assert!(!card(&server, "Mira").can_log_in, "no password");
    assert!(
        !card(&server, "Raijin").can_log_in,
        "no login: MudPlay plays it"
    );
    // The page reads them off the feed's cards.
    let v = serde_json::to_value(card(&server, "Ermias")).unwrap();
    assert_eq!(
        (&v["can_log_in"], &v["in_play"]),
        (&true.into(), &false.into())
    );
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn status_shows_who_is_in_play() {
    let (sm, _dir, server) = server().await;
    assert!(
        card(&server, "Raijin").in_play,
        "the main character always is"
    );
    assert!(!card(&server, "Ermias").in_play);
    let mut rx = server.subscribe();
    server.order("Ermias", Order::Start).unwrap();
    assert!(card(&server, "Ermias").in_play, "logging in");
    until(&mut rx, state("Ermias", SessionState::InGame)).await;
    server.order("Ermias", Order::Stop).unwrap();
    until(&mut rx, offline("Ermias")).await;
    assert!(!card(&server, "Ermias").in_play, "logged out by the user");
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_went_offline_by_itself_stays_until_dismissed() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    server.order("Kade", Order::Start).unwrap();
    until(&mut rx, offline("Kade")).await;
    let c = card(&server, "Kade");
    assert!(c.in_play, "kept, so the reason isn't lost");
    assert!(c.offline.is_some());
    server.order("Kade", Order::Dismiss).unwrap();
    assert!(!card(&server, "Kade").in_play);
    // Only an offline card is dismissed.
    server.order("Ermias", Order::Start).unwrap();
    until(&mut rx, state("Ermias", SessionState::InGame)).await;
    assert!(server.order("Ermias", Order::Dismiss).is_err());
    assert!(card(&server, "Ermias").in_play);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// A start after a dismissal is in play again; a second failure keeps it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_dismissed_bot_comes_back_when_logged_in() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    server.order("Kade", Order::Start).unwrap();
    until(&mut rx, offline("Kade")).await;
    server.order("Kade", Order::Dismiss).unwrap();
    server.order("Kade", Order::Start).unwrap();
    assert!(card(&server, "Kade").in_play);
    until(&mut rx, offline("Kade")).await;
    assert!(card(&server, "Kade").in_play);
    server.shutdown().await;
    sm.stop().await.unwrap();
}
