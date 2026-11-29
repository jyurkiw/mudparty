//! Loops (#18, design §14.7) on the stock world's Newhaven: a bot runs a routine that loops
//! round the village entrance, the weapons shop and the armour shop, sending a command at
//! the armour shop, and goes round more than once.

use std::fs;
use std::time::Duration;

use mp_engine::{Report, RoutinePart, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::{BotEvent, Server, compile_places};
use tokio::time::{Instant, timeout};

const ROUTINE: &str = "schema: 1
name: shops
places: newhaven
do:
  - loop:
      - village-entrance
      - weapons-shop
      - { at: armour-shop, command: look, delay: 1s }
";

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_loops_round_its_waypoints() {
    let sm = StockSilvermere::start(
        &[StockChar {
            room: 2140,
            ..StockChar::new("Ermias", "Warrior")
        }],
        false,
    )
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        root.join("mudparty.toml"),
        format!(
            "schema = 1\nlogoff_timeout = \"5s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    compile_places(root, Some("newhaven")).unwrap();
    fs::create_dir_all(root.join("routines")).unwrap();
    fs::write(root.join("routines/shops.yaml"), ROUTINE).unwrap();
    fs::create_dir_all(root.join("characters")).unwrap();
    fs::write(
        root.join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { combat: false, rest: false }\nroutine: shops\n",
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
    // Each waypoint it sets out for, in order, and the lines it sends. (A waypoint with no
    // command or delay is left as soon as it's reached, so `to` is what shows each one.)
    let mut at = Vec::new();
    let mut sent = Vec::new();
    let deadline = Instant::now() + WAIT * 3;
    while at.len() < 5 {
        let left = deadline.saturating_duration_since(Instant::now());
        let e = timeout(left, rx.recv())
            .await
            .unwrap_or_else(|_| panic!("the loop stalled: at {at:?}, sent {sent:?}"))
            .unwrap();
        if let BotEvent::Session { report, .. } = e {
            match report {
                Report::Routine(RoutinePart::Looping { to: n, of: 3 }) => at.push(n),
                Report::Sent(line) => sent.push(line),
                Report::State(SessionState::Offline(o)) => panic!("offline: {o:?}"),
                _ => {}
            }
        }
    }
    // Round in order: each waypoint after the one before, and back to the first.
    for w in at.windows(2) {
        assert_eq!(w[1], w[0] % 3 + 1, "out of order: {at:?}; sent {sent:?}");
    }
    assert!(at.contains(&1) && at.contains(&3), "{at:?}");
    // The armour shop's command, once a visit.
    assert!(sent.iter().any(|l| l == "look"), "{sent:?}");
    let card = server
        .party()
        .into_iter()
        .find(|c| c.name == "Ermias")
        .unwrap();
    assert!(
        card.routine
            .as_deref()
            .is_some_and(|r| r.starts_with("looping")),
        "{:?}",
        card.routine
    );
    tokio::time::sleep(Duration::from_millis(10)).await;
    server.shutdown().await;
    sm.stop().await.unwrap();
}
