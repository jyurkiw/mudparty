//! Reloading a character file from its card (#94): the file is checked as `check` does,
//! and a running bot takes it without logging off, at its next safe point (not fighting,
//! walking or resting): combat, rest, automation, remote, party and routine. Only a changed
//! `login` restarts it, logging off and on. Anything wrong (a file that doesn't read or has
//! a problem, a bot that couldn't log in again) refuses the reload, and the bot runs on as
//! it was. On the stock world.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::{BotEvent, Order, Server};
use serde_json::json;
use tokio::sync::broadcast;
use tokio::time::timeout;

const ERMIAS: &str = "schema: 1
name: Ermias
class: Warrior
login:
  account: Ermias
combat:
  targeting: [kill_order, assist_leader]
  melee: a
";

/// A data root for the stock world `sm`, with Ermias's file and password.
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
    fs::write(dir.join("characters/Ermias.yaml"), ERMIAS).unwrap();
    fs::write(
        dir.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n",
    )
    .unwrap();
}

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let sm = StockSilvermere::start(&[StockChar::new("Ermias", "Warrior")], false)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();
    (sm, dir, server)
}

/// Waits for an event that satisfies `want`.
async fn until(
    rx: &mut broadcast::Receiver<BotEvent>,
    want: impl Fn(&BotEvent) -> bool,
) -> BotEvent {
    loop {
        let e = timeout(WAIT, rx.recv())
            .await
            .expect("the event came in time")
            .expect("events flow");
        if want(&e) {
            return e;
        }
    }
}

fn state(s: SessionState) -> impl Fn(&BotEvent) -> bool {
    move |e| {
        *e == BotEvent::Session {
            name: "Ermias".into(),
            report: Report::State(s.clone()),
        }
    }
}

fn offline(e: &BotEvent) -> bool {
    matches!(
        e,
        BotEvent::Session {
            report: Report::State(SessionState::Offline(_)),
            ..
        }
    )
}

/// No logoff for a while: the bot ran on.
async fn runs_on(rx: &mut broadcast::Receiver<BotEvent>) {
    let quiet = timeout(Duration::from_secs(3), async {
        loop {
            match rx.recv().await {
                Ok(e) if offline(&e) => return e,
                Ok(_) => {}
                Err(_) => std::future::pending::<()>().await,
            }
        }
    })
    .await;
    assert!(quiet.is_err(), "the bot went offline: {quiet:?}");
}

async fn in_game(server: &Arc<Server>) -> broadcast::Receiver<BotEvent> {
    let mut rx = server.subscribe();
    server.start_bot("Ermias").unwrap();
    until(&mut rx, state(SessionState::InGame)).await;
    rx
}

/// The bot's lines sent to the game, for `wait`, as they come; and whether it went offline.
async fn sends(rx: &mut broadcast::Receiver<BotEvent>, wait: Duration) -> (Vec<String>, bool) {
    let mut sent = Vec::new();
    let mut off = false;
    let _ = timeout(wait, async {
        loop {
            match rx.recv().await {
                Ok(BotEvent::Session {
                    report: Report::Sent(line),
                    ..
                }) => sent.push(line),
                Ok(e) if offline(&e) => off = true,
                Ok(_) => {}
                Err(_) => std::future::pending::<()>().await,
            }
        }
    })
    .await;
    (sent, off)
}

/// Waits until the bot sends `line`, failing if it goes offline first.
async fn until_sent(rx: &mut broadcast::Receiver<BotEvent>, line: &str) {
    let e = until(rx, |e| {
        offline(e) || matches!(e, BotEvent::Session { report: Report::Sent(l), .. } if l == line)
    })
    .await;
    assert!(!offline(&e), "the bot went offline before sending {line:?}");
}

fn bot_starts(dir: &Path) -> usize {
    let log = fs::read_to_string(dir.join("logs/server.jsonl")).unwrap();
    log.matches("\"bot_start\"").count()
}

/// Ermias in the arena, targeting the practice dummy with nothing to hit it with.
const UNARMED: &str = "schema: 1
name: Ermias
class: Warrior
login:
  account: Ermias
combat:
  targeting:
    - priority: [\"practice dummy\"]
";

// The setup evening's slow loop (#94): `melee: a` forgotten, added, and taken at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_combat_change_applies_without_a_logoff() {
    let (sm, dir, server) = server().await;
    fs::write(dir.path().join("characters/Ermias.yaml"), UNARMED).unwrap();
    let mut rx = in_game(&server).await;
    let (sent, off) = sends(&mut rx, Duration::from_secs(3)).await;
    assert!(!off);
    assert!(
        !sent.iter().any(|l| l.contains("practice dummy")),
        "it attacked with nothing to attack with: {sent:?}"
    );
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        format!(
            "{UNARMED}  melee: a
"
        ),
    )
    .unwrap();
    let said = server.order("Ermias", Order::Reload).unwrap();
    assert!(said.contains("without logging off"), "{said}");
    until_sent(&mut rx, "a practice dummy").await;
    assert_eq!(server.running(), ["Ermias"]);
    assert_eq!(bot_starts(dir.path()), 1);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// Mid-fight the change waits: the practice dummy doesn't go down, so the fight goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_mid_fight_waits_for_a_safe_point() {
    let (sm, dir, server) = server().await;
    let armed = format!(
        "{UNARMED}  melee: a
"
    );
    fs::write(dir.path().join("characters/Ermias.yaml"), &armed).unwrap();
    let mut rx = in_game(&server).await;
    until_sent(&mut rx, "a practice dummy").await;
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        format!(
            "{armed}rest:
  start_when_any: {{ hp: 10% }}
"
        ),
    )
    .unwrap();
    server.order("Ermias", Order::Reload).unwrap();
    until(&mut rx, |e| {
        matches!(
            e,
            BotEvent::Session {
                report: Report::ConfigWaiting { .. },
                ..
            }
        )
    })
    .await;
    let applied = timeout(Duration::from_secs(4), async {
        loop {
            if let Ok(BotEvent::Session {
                report: Report::ConfigApplied { .. },
                ..
            }) = rx.recv().await
            {
                return;
            }
        }
    })
    .await;
    assert!(applied.is_err(), "the change was applied mid-fight");
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rest_change_applies_without_a_logoff() {
    let (sm, dir, server) = server().await;
    let quiet = "schema: 1
name: Ermias
class: Warrior
login:
  account: Ermias
";
    fs::write(dir.path().join("characters/Ermias.yaml"), quiet).unwrap();
    let mut rx = in_game(&server).await;
    let (sent, _) = sends(&mut rx, Duration::from_secs(2)).await;
    assert!(!sent.iter().any(|l| l == "rest"), "{sent:?}");
    // Below 9999 HP: rest at once.
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        format!(
            "{quiet}rest:
  start_when_any: {{ hp: 9999 }}
  tell_leader: false
"
        ),
    )
    .unwrap();
    server.order("Ermias", Order::Reload).unwrap();
    until_sent(&mut rx, "rest").await;
    assert_eq!(bot_starts(dir.path()), 1);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// A switch set by hand stays as it was set: the file's applies only where the file changed.
#[tokio::test(flavor = "multi_thread")]
async fn a_switch_set_by_hand_stays_through_a_reload() {
    let (sm, dir, server) = server().await;
    let mut rx = in_game(&server).await;
    server
        .order(
            "Ermias",
            Order::Toggle {
                switch: "combat".into(),
                on: false,
            },
        )
        .unwrap();
    until(
        &mut rx,
        |e| matches!(e, BotEvent::Session { report: Report::Automation(a), .. } if !a.combat),
    )
    .await;
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        ERMIAS.replace("[kill_order, assist_leader]", "[assist_leader, kill_order]"),
    )
    .unwrap();
    server.order("Ermias", Order::Reload).unwrap();
    until(&mut rx, |e| {
        matches!(
            e,
            BotEvent::Session {
                report: Report::ConfigApplied { .. },
                ..
            }
        )
    })
    .await;
    let card = server
        .party()
        .into_iter()
        .find(|c| c.name == "Ermias")
        .unwrap();
    assert!(!card.automation.combat, "{:?}", card.automation);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_change_restarts_the_bot() {
    let (sm, dir, server) = server().await;
    let mut rx = in_game(&server).await;
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        ERMIAS.replace(
            "account: Ermias",
            "account: Ermias
  takeover: false",
        ),
    )
    .unwrap();
    let said = server.order("Ermias", Order::Reload).unwrap();
    assert!(said.contains("restart"), "{said}");
    until(&mut rx, offline).await;
    until(&mut rx, state(SessionState::InGame)).await;
    assert_eq!(server.running(), ["Ermias"]);
    assert_eq!(bot_starts(dir.path()), 2);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_with_a_problem_is_not_reloaded_and_the_bot_runs_on() {
    let (sm, dir, server) = server().await;
    let mut rx = in_game(&server).await;
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        format!("{ERMIAS}statline: \"[MA=%m]:\"\n"),
    )
    .unwrap();
    let why = server.order("Ermias", Order::Reload).unwrap_err();
    assert!(why.contains("statline"), "{why}");
    runs_on(&mut rx).await;
    assert_eq!(server.running(), ["Ermias"]);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// A bot that couldn't log in again isn't logged off for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_the_bot_couldn_t_start_on_is_not_reloaded() {
    let (sm, dir, server) = server().await;
    let mut rx = in_game(&server).await;
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        ERMIAS.replace("account: Ermias", "account: Nobody"),
    )
    .unwrap();
    let why = server.order("Ermias", Order::Reload).unwrap_err();
    assert!(why.contains("Nobody"), "{why}");
    runs_on(&mut rx).await;
    assert_eq!(server.running(), ["Ermias"]);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_character_not_running_has_its_file_read_again() {
    let (sm, dir, server) = server().await;
    let said = server.order("Ermias", Order::Reload).unwrap();
    assert!(said.contains("reloaded"), "{said}");
    assert!(server.running().is_empty());
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        "schema: 1\nname: [\n",
    )
    .unwrap();
    assert!(server.order("Ermias", Order::Reload).is_err());
    fs::remove_file(dir.path().join("characters/Ermias.yaml")).unwrap();
    let why = server.order("Ermias", Order::Reload).unwrap_err();
    assert!(why.contains("no file"), "{why}");
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// The page's feed: the result says which order it answers, so the page can show a failed
// reload on its card.
#[tokio::test(flavor = "multi_thread")]
async fn the_feed_s_result_names_the_reload() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    let (sm, dir, server) = server().await;
    let addr = mudparty_server::web::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws/ui")).await.unwrap();
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        format!("{ERMIAS}statline: \"[MA=%m]:\"\n"),
    )
    .unwrap();
    let ask = json!({"v": 1, "type": "order", "name": "Ermias", "order": "reload"});
    ws.send(Message::Text(ask.to_string().into()))
        .await
        .unwrap();
    let r = loop {
        let Some(Ok(Message::Text(t))) = ws.next().await else {
            panic!("the feed closed");
        };
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        if v["type"] == "result" {
            break v;
        }
    };
    assert_eq!(r["order"], "reload", "{r}");
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["message"].as_str().unwrap().contains("statline"), "{r}");
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// A password written into secrets.yaml by hand is used at the next login, with no restart
// of the server (#94).
#[tokio::test(flavor = "multi_thread")]
async fn secrets_yaml_is_read_again_at_each_login() {
    let (sm, dir, server) = server().await;
    fs::write(dir.path().join("secrets.yaml"), "accounts: {}\n").unwrap();
    let why = server.start_bot("Ermias").unwrap_err().to_string();
    assert!(why.contains("Ermias"), "{why}");
    fs::write(
        dir.path().join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n",
    )
    .unwrap();
    let mut rx = in_game(&server).await;
    runs_on(&mut rx).await;
    server.shutdown().await;
    sm.stop().await.unwrap();
}
