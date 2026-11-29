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
    // What came on the way, for the failure: the last few dozen reports.
    let mut seen: std::collections::VecDeque<String> = Default::default();
    loop {
        assert!(
            Instant::now() < deadline,
            "never saw {what}; the last reports:\n{}",
            seen.iter().cloned().collect::<Vec<_>>().join("\n")
        );
        while let Ok(Ok(ev)) = timeout(Duration::from_millis(100), rx.recv()).await {
            if let BotEvent::Session { report, .. } = ev {
                if want(&report) {
                    return report;
                }
                if seen.len() == 60 {
                    seen.pop_front();
                }
                seen.push_back(format!("{report:?}"));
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

// The low-HP escape (#16): below `flee_below` and attacked, it steps out of the arena.
#[tokio::test(flavor = "multi_thread")]
async fn below_flee_below_and_attacked_it_steps_out() {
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
            "schema = 1
logoff_timeout = \"5s\"
[game]
host = \"127.0.0.1\"
port = {port}
[gamedata]
silvermere_db = \"{db}\"
"
        ),
    )
    .unwrap();
    fs::create_dir_all(root.join("characters")).unwrap();
    fs::write(
        root.join("characters/Ermias.yaml"),
        "schema: 1
name: Ermias
login:
  account: Ermias
automation: { rest: false }
combat:
  targeting: [fight_back]
  melee: a
  flee_below: 50%
",
    )
    .unwrap();
    fs::write(
        root.join("secrets.yaml"),
        "accounts:
  Ermias: \"ermias1\"
",
    )
    .unwrap();
    let server = Server::start(root).await.unwrap();
    let mut rx = server.subscribe();
    server.start_bot("Ermias").unwrap();
    until(&sm, &mut rx, "in the game", |r| {
        *r == Report::State(SessionState::InGame)
    })
    .await;
    // Hurt already: 300 of 1,000, below the line, and nothing to undo it (#129). Room to
    // flee in: a kobold thief stabs for up to 8 several times a round, and on the test's
    // clock a few rounds can pass before a prompt, so 30 of 100 could go below 0 first,
    // and a mortally wounded character can't move.
    sm.without_hit_spells().await;
    sm.on_world(|w| {
        for id in w.session_ids() {
            if let Some(p) = w.session_mut(id).and_then(|s| s.character.as_mut())
                && p.firstname == "Ermias"
            {
                p.maxhp = 1_000;
                p.hp = 300;
            }
        }
    })
    .await;
    // A monster attacks; the bot steps out, says so, and is somewhere else.
    until(
        &sm,
        &mut rx,
        "a flee",
        |r| matches!(r, Report::Note(n) if n.starts_with("fleeing")),
    )
    .await;
    until(
        &sm,
        &mut rx,
        "another room",
        |r| matches!(r, Report::Room { room, .. } if *room != 2150),
    )
    .await;
    server.shutdown().await;
    sm.stop().await.unwrap();
}
