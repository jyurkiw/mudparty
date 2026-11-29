//! Sheets kept in `mudparty.sqlite` (#10, design §6.9): what a bot's sheet last showed is
//! there when the server starts again, before the bot logs in; so a card shows its sheet,
//! and a party's banker is picked by charm, with nobody in the game.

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
            "schema = 1\nlogoff_timeout = \"5s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.join("characters")).unwrap();
    fs::write(
        dir.join("characters/Kasimir.yaml"),
        "schema: 1\nname: Kasimir\nlogin:\n  account: Kasimir\nautomation: { combat: false, rest: false }\n",
    )
    .unwrap();
    fs::write(
        dir.join("secrets.yaml"),
        "accounts:\n  Kasimir: \"kasimir1\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("parties")).unwrap();
    fs::write(
        dir.join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Kasimir]\nmoney:\n  banker: highest_charm\n",
    )
    .unwrap();
}

fn card(server: &Server) -> Card {
    server
        .party()
        .into_iter()
        .find(|c| c.name == "Kasimir")
        .unwrap()
}

async fn in_game(rx: &mut broadcast::Receiver<BotEvent>) {
    let deadline = Instant::now() + WAIT;
    loop {
        let wait = deadline.saturating_duration_since(Instant::now());
        let e = timeout(wait, rx.recv())
            .await
            .expect("never in the game")
            .unwrap();
        if let BotEvent::Session {
            report: Report::State(SessionState::InGame),
            ..
        } = &e
        {
            return;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sheet_is_there_after_a_restart_before_the_bot_logs_in() {
    let sm = StockSilvermere::start(&[StockChar::new("Kasimir", "Mage").knows(&["mmis"])], false)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    {
        let server: Arc<Server> = Server::start(dir.path()).await.unwrap();
        let mut rx = server.subscribe();
        server.start_bot("Kasimir").unwrap();
        in_game(&mut rx).await;
        let deadline = Instant::now() + WAIT;
        loop {
            let s = card(&server).sheet;
            if s.status.is_some() && s.inventory.is_some() && s.spells.is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "the sheet never read: {s:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        server.shutdown().await;
    }
    // A new server on the same data root, nobody started.
    let server = Server::start(dir.path()).await.unwrap();
    let c = card(&server);
    assert!(!c.running);
    let st = c.sheet.status.expect("the status kept");
    assert_eq!(st.class, "Mage");
    assert!(c.sheet.inventory.is_some(), "the inventory kept");
    assert!(
        c.sheet
            .spells
            .is_some_and(|l| l.iter().any(|s| s.short == "mmis")),
        "the spells kept"
    );
    // The party's banker, by the charm the kept sheet shows.
    let p = server
        .parties()
        .into_iter()
        .find(|p| p.name == "main")
        .unwrap();
    assert_eq!(p.banker.map(|b| b.name).as_deref(), Some("Kasimir"));
    server.shutdown().await;
    sm.stop().await.unwrap();
}
