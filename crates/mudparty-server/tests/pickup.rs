//! Picking up coins (#102) on the stock world: coins lying where a bot stands are picked up
//! once it sees them, and its sheet shows them back.

use std::fs;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::{BotEvent, Order, Server};
use tokio::time::{Instant, timeout};

#[tokio::test(flavor = "multi_thread")]
async fn coins_on_the_floor_are_picked_up() {
    let mut ermias = StockChar {
        room: 2140,
        ..StockChar::new("Ermias", "Warrior")
    };
    ermias.silver = 100;
    let sm = StockSilvermere::start(&[ermias], false).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let port = sm.telnet_addr().port();
    let db = sm.db_path().display().to_string().replace('\\', "/");
    fs::write(
        root.join("mudparty.toml"),
        format!(
            "schema = 1\nlogoff_timeout = \"5s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(root.join("characters")).unwrap();
    fs::write(
        root.join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { combat: false, rest: false }\n",
    )
    .unwrap();
    fs::write(
        root.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n",
    )
    .unwrap();
    let server = Server::start(root).await.unwrap();
    let mut rx = server.subscribe();
    server.start_bot("Ermias").unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        let e = timeout(
            deadline.saturating_duration_since(Instant::now()),
            rx.recv(),
        )
        .await
        .expect("never in the game")
        .unwrap();
        if let BotEvent::Session {
            report: Report::State(SessionState::InGame),
            ..
        } = e
        {
            break;
        }
    }
    let silver = || {
        server
            .party()
            .into_iter()
            .find(|c| c.name == "Ermias")
            .and_then(|c| c.sheet.inventory)
            .map(|i| i.coins.silver)
    };
    let wait_for = |want: u64, what: &'static str| {
        let deadline = Instant::now() + WAIT;
        let silver = &silver;
        async move {
            while silver() != Some(want) {
                assert!(Instant::now() < deadline, "{what}: silver {:?}", silver());
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    };
    wait_for(100, "the sheet read").await;
    // Half on the floor; a look shows it, and the bot picks it up by itself.
    for line in ["drop 50 silver", "look"] {
        server
            .order("Ermias", Order::Command { text: line.into() })
            .unwrap();
    }
    // The get goes out, and the sheet read after it shows the silver back.
    let deadline = Instant::now() + WAIT;
    loop {
        let events: Vec<String> = server
            .party()
            .into_iter()
            .find(|c| c.name == "Ermias")
            .unwrap()
            .events
            .into_iter()
            .collect();
        if events.iter().any(|e| e == "> get silver") {
            break;
        }
        assert!(Instant::now() < deadline, "never picked up: {events:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    wait_for(100, "picked up again").await;
    server.shutdown().await;
    sm.stop().await.unwrap();
}
