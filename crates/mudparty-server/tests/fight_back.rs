//! fight_back (#85, design §6.4) on the stock world: a bot whose only targeting rule is
//! `fight_back` stands in Newhaven's arena, starts nothing itself, and fights the monsters
//! that come and attack it, read from their own attack words.

use std::fs;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::{BotEvent, Server};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

/// Waits for a report `want` picks, running the game's clock as it waits.
async fn until(
    sm: &StockSilvermere,
    rx: &mut broadcast::Receiver<BotEvent>,
    what: &str,
    want: impl Fn(&Report) -> bool,
) -> Report {
    let deadline = Instant::now() + WAIT * 3;
    loop {
        assert!(Instant::now() < deadline, "never saw {what}");
        while let Ok(Ok(ev)) = timeout(Duration::from_millis(100), rx.recv()).await {
            if let BotEvent::Session { report, .. } = ev
                && want(&report)
            {
                return report;
            }
        }
        sm.tick(2).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_with_only_fight_back_fights_what_attacks_it() {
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
    fs::create_dir_all(root.join("characters")).unwrap();
    fs::write(
        root.join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { rest: false }\ncombat:\n  targeting: [fight_back]\n  melee: a\n",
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
    until(&sm, &mut rx, "in the game", |r| {
        *r == Report::State(SessionState::InGame)
    })
    .await;
    // Enough HP to stand the arena's monsters, and nothing to undo it (#129).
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
    // The clock runs, a monster comes and attacks, and the bot fights back: a target, which
    // only fight_back could have given it.
    let Report::Fight { target, .. } = until(&sm, &mut rx, "a fight back", |r| {
        matches!(
            r,
            Report::Fight {
                target: Some(_),
                ..
            }
        )
    })
    .await
    else {
        unreachable!()
    };
    let target = target.unwrap();
    assert!(!target.is_empty());
    // And it attacks it.
    until(
        &sm,
        &mut rx,
        "an attack",
        |r| matches!(r, Report::Sent(line) if line.starts_with("a ")),
    )
    .await;
    server.shutdown().await;
    sm.stop().await.unwrap();
}
