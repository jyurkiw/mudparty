//! The main character's sheet (#10, design §6.9, §10.4 scenario 12): played in MudPlay, its
//! sheet fills from the commands the user types, with nothing injected; the page's Refresh
//! injects `st`, `i` and `spells` into the session.

use std::fs;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_parse::Item;
use mp_silvermere::{RawClient, StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Order, Server, proxy};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

const RAIJIN: &str = "schema: 1\nname: Raijin\nclass: Warrior\n";

async fn in_game(rx: &mut broadcast::Receiver<BotEvent>, who: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        let wait = deadline.saturating_duration_since(Instant::now());
        let e = timeout(wait, rx.recv())
            .await
            .unwrap_or_else(|_| panic!("{who} never in the game"))
            .unwrap();
        if let BotEvent::Session {
            name,
            report: Report::State(SessionState::InGame),
        } = &e
            && name == who
        {
            return;
        }
    }
}

fn card(server: &Server) -> Card {
    server
        .party()
        .into_iter()
        .find(|c| c.name == "Raijin")
        .unwrap()
}

async fn eventually(server: &Server, what: &str, ok: impl Fn(&Card) -> bool) {
    let deadline = Instant::now() + WAIT;
    loop {
        let c = card(server);
        if ok(&c) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "never: {what}\nsheet {:?}\nevents {:?}",
            c.sheet,
            c.events
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_main_character_s_sheet_fills_from_typing_and_refresh_injects() {
    let mut raijin = StockChar::new("Raijin", "Warrior");
    raijin.silver = 30;
    let sm = StockSilvermere::start(&[raijin], false).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let port = sm.telnet_addr().port();
    let db = sm.db_path().display().to_string().replace('\\', "/");
    fs::write(
        dir.path().join("mudparty.toml"),
        format!(
            "schema = 1\nmain_character = \"Raijin\"\nlogoff_timeout = \"5s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("characters")).unwrap();
    fs::write(dir.path().join("characters/Raijin.yaml"), RAIJIN).unwrap();
    let server = Server::start(dir.path()).await.unwrap();
    let addr = proxy::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let mut rx = server.subscribe();
    let mut mudplay = RawClient::log_in(addr, "Raijin", "raijin1").await.unwrap();
    in_game(&mut rx, "Raijin").await;
    // Nothing is injected at login: the sheet waits for what the user types.
    assert!(card(&server).sheet.inventory.is_none());
    mudplay.send("i").await.unwrap();
    mudplay
        .read_until(|i| matches!(i, Item::Prompt(_)))
        .await
        .unwrap();
    eventually(&server, "the inventory from a typed i", |c| {
        c.sheet
            .inventory
            .as_ref()
            .is_some_and(|i| i.coins.silver >= 30)
    })
    .await;
    assert!(card(&server).sheet.status.is_none(), "st wasn't typed");
    // Refresh injects the rest.
    server.order("Raijin", Order::Refresh).unwrap();
    eventually(&server, "the status and spells from Refresh", |c| {
        c.sheet.status.is_some() && c.sheet.spells.as_ref().is_some_and(Vec::is_empty)
    })
    .await;
    server.shutdown().await;
    mudplay.read_to_close().await.unwrap();
    sm.stop().await.unwrap();
}
