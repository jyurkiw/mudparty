//! Rooms' keepers (#89) on the stock world: a bot whose combat takes `priority: ["*"]`
//! stands in Newhaven's weapons shop beside Nathaniel, its keeper, without a fight, and
//! buys a club there.

use std::fs;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::{BotEvent, Order, Server, compile_places};
use tokio::time::{Instant, timeout};

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_fighting_anything_leaves_the_shopkeeper_alone() {
    let mut ermias = StockChar {
        room: 2141,
        ..StockChar::new("Ermias", "Warrior")
    };
    ermias.silver = 500;
    let sm = StockSilvermere::start(&[ermias], false).await.unwrap();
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
    // The room files say who keeps each room.
    compile_places(root, Some("newhaven")).unwrap();
    fs::create_dir_all(root.join("characters")).unwrap();
    fs::write(
        root.join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { rest: false }\ncombat:\n  targeting:\n    - priority: [\"*\"]\n  melee: a\n",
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
    // In the game, then a while beside Nathaniel: no target, no attack.
    let mut sent = Vec::new();
    let mut in_game = false;
    let deadline = Instant::now() + WAIT;
    let mut quiet_until = None;
    loop {
        if let Some(until) = quiet_until
            && Instant::now() >= until
        {
            break;
        }
        assert!(Instant::now() < deadline, "never in the game");
        let Ok(Ok(e)) = timeout(Duration::from_millis(200), rx.recv()).await else {
            continue;
        };
        if let BotEvent::Session { report, .. } = e {
            match report {
                Report::State(SessionState::InGame) if !in_game => {
                    in_game = true;
                    // A look, so the room and Nathaniel are seen fresh.
                    server
                        .order(
                            "Ermias",
                            Order::Command {
                                text: String::new(),
                            },
                        )
                        .ok();
                    quiet_until = Some(Instant::now() + Duration::from_secs(8));
                }
                Report::Fight {
                    target: Some(t), ..
                } => panic!("it went for {t}"),
                Report::Sent(line) => sent.push(line),
                _ => {}
            }
        }
    }
    assert!(
        !sent.iter().any(|l| l.to_lowercase().contains("nathaniel")),
        "{sent:?}"
    );
    // And it shops there.
    server
        .order(
            "Ermias",
            Order::Command {
                text: "buy club".into(),
            },
        )
        .unwrap();
    server.order("Ermias", Order::Refresh).unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        let c = server
            .party()
            .into_iter()
            .find(|c| c.name == "Ermias")
            .unwrap();
        if c.sheet
            .inventory
            .is_some_and(|i| i.items.iter().any(|x| x.name == "club"))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "never bought the club: {:?}",
            c.events
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}
