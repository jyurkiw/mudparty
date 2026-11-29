//! One attack an engagement (#87) on the stock world: a bot fighting Newhaven's arena
//! monsters as they come sends each attack once, not again just after `*Combat Engaged*`
//! (which silvermere answers `*Combat Off*`, breaking the fight off).

use std::fs;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::{BotEvent, Server, compile_places};
use tokio::time::{Instant, timeout};

#[tokio::test(flavor = "multi_thread")]
async fn each_attack_goes_once_per_fight() {
    let sm = StockSilvermere::start(
        &[StockChar {
            room: 2150,
            ..StockChar::new("Ermias", "Warrior")
        }],
        true,
    )
    .await
    .unwrap();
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
    // The room files, so "*" leaves the keepers alone (#89).
    compile_places(root, Some("newhaven")).unwrap();
    fs::create_dir_all(root.join("characters")).unwrap();
    fs::write(
        root.join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { rest: false }\ncombat:\n  targeting:\n    - priority: [\"*\"]\n    - fight_back\n  melee: a\n",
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
    // Each line sent, with when, while the game's clock runs and the arena fills.
    let mut sent: Vec<(Instant, String)> = Vec::new();
    let mut boosted = false;
    let mut kills = 0;
    let deadline = Instant::now() + WAIT * 3;
    while kills < 2 {
        assert!(
            Instant::now() < deadline,
            "fewer than two kills: sent {:?}",
            sent.iter().map(|(_, l)| l).collect::<Vec<_>>()
        );
        while let Ok(Ok(e)) = timeout(Duration::from_millis(100), rx.recv()).await {
            let BotEvent::Session { report, .. } = e else {
                continue;
            };
            match report {
                Report::State(SessionState::InGame) if !boosted => {
                    boosted = true;
                    sm.without_hit_spells().await;
                    sm.on_world(|w| {
                        for id in w.session_ids() {
                            if let Some(p) = w.session_mut(id).and_then(|s| s.character.as_mut())
                                && p.firstname == "Ermias"
                            {
                                p.maxhp = 20_000;
                                p.hp = 20_000;
                            }
                        }
                    })
                    .await;
                }
                Report::Sent(line) => sent.push((Instant::now(), line)),
                Report::Exp { .. } => kills += 1,
                _ => {}
            }
        }
        sm.tick(2).await;
    }
    // No attack sent again within a second of the same one: that was the double send.
    let attacks: Vec<&(Instant, String)> =
        sent.iter().filter(|(_, l)| l.starts_with("a ")).collect();
    assert!(!attacks.is_empty());
    for w in attacks.windows(2) {
        let (t0, a) = w[0];
        let (t1, b) = w[1];
        assert!(
            !(a == b && t1.duration_since(*t0) < Duration::from_secs(1)),
            "{a:?} sent twice in a row: {:?}",
            attacks.iter().map(|(_, l)| l).collect::<Vec<_>>()
        );
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}
