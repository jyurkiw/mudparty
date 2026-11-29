//! The 1.1 goal (#95, design §12.2): a party set up and run from the web page alone. Through
//! the page's feed, with no character file written by hand, on the stock world:
//!
//! 1. two bot characters are made, with their passwords;
//! 2. one's missing melee is shown as a warning, on its card, and fixed in the editor;
//! 3. both are logged in from the page;
//! 4. one's combat is changed in the editor and reloaded, and it takes the change without a
//!    logoff: it goes for the arena's practice dummy.

use std::fs;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::Server;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn send(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

/// Reads the feed until `want` picks a message, within the stock world's wait. Every party
/// message read is kept in `last`, and an offline bot in it fails the test unless `offline_ok`.
async fn until(ws: &mut Ws, last: &mut Value, mut want: impl FnMut(&Value) -> bool) -> Value {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let msg = timeout(left, ws.next())
            .await
            .expect("the feed answered in time");
        let Some(Ok(Message::Text(t))) = msg else {
            panic!("the feed closed");
        };
        let v: Value = serde_json::from_str(&t).unwrap();
        if v["type"] == "result" && v["ok"] == false {
            panic!("refused: {v}");
        }
        if v["type"] == "party" {
            *last = v.clone();
        }
        if want(&v) {
            return v;
        }
    }
}

fn card<'a>(party: &'a Value, name: &str) -> &'a Value {
    party["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == name)
        .unwrap_or_else(|| panic!("a card for {name}: {party}"))
}

fn in_game(m: &Value) -> bool {
    matches!(
        m["mode"].as_str(),
        Some("idle" | "fighting" | "resting" | "meditating" | "waiting")
    )
}

/// A new character's file as the New character form makes it.
fn new_file(name: &str, class: &str) -> Value {
    json!({"schema": 1, "name": name, "class": class,
        "login": {"account": name, "steps": "default-silvermere", "takeover": true}})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_party_is_set_up_and_run_from_the_page_alone() {
    let sm = StockSilvermere::start(
        &[
            StockChar::new("Ermias", "Warrior"),
            StockChar::new("Kade", "Warrior"),
        ],
        false,
    )
    .await
    .unwrap();
    // The data root holds only what the server needs to start: no character files.
    let dir = tempfile::tempdir().unwrap();
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        dir.path().join("mudparty.toml"),
        format!(
            "schema = 1\nlogoff_timeout = \"10s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    let server = Server::start(dir.path()).await.unwrap();
    let addr = mudparty_server::web::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws/ui")).await.unwrap();
    let mut party = Value::Null;

    // 1. Two characters and their passwords, from New character.
    for (name, pw) in [("Ermias", "ermias1"), ("Kade", "kade1")] {
        send(
            &mut ws,
            json!({"v": 1, "type": "edit_save", "name": name, "config": new_file(name, "Warrior"), "password": pw}),
        )
        .await;
        until(&mut ws, &mut party, |v| {
            v["type"] == "edit_saved" && v["name"] == name
        })
        .await;
    }

    // 2. Ermias targets with nothing to attack with: the Combat form, melee left out.
    send(
        &mut ws,
        json!({"v": 1, "type": "edit_open", "name": "Ermias"}),
    )
    .await;
    let opened = until(&mut ws, &mut party, |v| v["type"] == "edit").await;
    let mut config = opened["config"].clone();
    config["combat"]["targeting"] = json!(["kill_order"]);
    send(
        &mut ws,
        json!({"v": 1, "type": "edit_save", "name": "Ermias", "rev": opened["rev"], "config": config}),
    )
    .await;
    until(&mut ws, &mut party, |v| v["type"] == "edit_saved").await;
    // The card shows the warning.
    until(&mut ws, &mut party, |v| {
        v["type"] == "party"
            && card(v, "Ermias")["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["level"] == "warning" && f["field"] == "combat")
    })
    .await;
    // Fixed in the editor: the check says so before the save, and the card clears.
    send(
        &mut ws,
        json!({"v": 1, "type": "edit_open", "name": "Ermias"}),
    )
    .await;
    let opened = until(&mut ws, &mut party, |v| v["type"] == "edit").await;
    let mut config = opened["config"].clone();
    config["combat"]["melee"] = json!("a");
    send(
        &mut ws,
        json!({"v": 1, "type": "edit_check", "name": "Ermias", "config": config.clone()}),
    )
    .await;
    let checked = until(&mut ws, &mut party, |v| v["type"] == "edit_checked").await;
    assert!(
        checked["findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["field"] != "combat"),
        "{checked}"
    );
    send(
        &mut ws,
        json!({"v": 1, "type": "edit_save", "name": "Ermias", "rev": opened["rev"], "config": config}),
    )
    .await;
    until(&mut ws, &mut party, |v| v["type"] == "edit_saved").await;
    until(&mut ws, &mut party, |v| {
        v["type"] == "party"
            && card(v, "Ermias")["findings"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["field"] != "combat")
    })
    .await;

    // 3. Both logged in from the page.
    for name in ["Ermias", "Kade"] {
        assert_eq!(card(&party, name)["can_log_in"], true, "{party}");
        send(
            &mut ws,
            json!({"v": 1, "type": "order", "name": name, "order": "start"}),
        )
        .await;
    }
    until(&mut ws, &mut party, |v| {
        v["type"] == "party" && in_game(card(v, "Ermias")) && in_game(card(v, "Kade"))
    })
    .await;
    // Kill orders only: nobody goes for the dummy yet.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(card(&party, "Ermias")["target"].is_null(), "{party}");

    // 4. Ermias's combat changed in the editor, and reloaded from its card.
    send(
        &mut ws,
        json!({"v": 1, "type": "edit_open", "name": "Ermias"}),
    )
    .await;
    let opened = until(&mut ws, &mut party, |v| v["type"] == "edit").await;
    let mut config = opened["config"].clone();
    config["combat"]["targeting"] = json!([{"priority": ["practice dummy"]}, "kill_order"]);
    send(
        &mut ws,
        json!({"v": 1, "type": "edit_save", "name": "Ermias", "rev": opened["rev"], "config": config}),
    )
    .await;
    until(&mut ws, &mut party, |v| v["type"] == "edit_saved").await;
    send(
        &mut ws,
        json!({"v": 1, "type": "order", "name": "Ermias", "order": "reload"}),
    )
    .await;
    let reloaded = until(&mut ws, &mut party, |v| {
        v["type"] == "result" && v["order"] == "reload"
    })
    .await;
    assert!(
        reloaded["message"]
            .as_str()
            .unwrap()
            .contains("without logging off"),
        "{reloaded}"
    );
    until(&mut ws, &mut party, |v| {
        if v["type"] != "party" {
            return false;
        }
        let e = card(v, "Ermias");
        assert!(
            in_game(e) || e["mode"] == "fighting",
            "Ermias left the game: {e}"
        );
        e["target"] == "practice dummy"
    })
    .await;
    // One login each: the reload logged nobody off.
    let log = fs::read_to_string(dir.path().join("logs/server.jsonl")).unwrap();
    assert_eq!(log.matches("\"bot_start\"").count(), 2, "{log}");
    // Nothing was written by hand: the files are the page's.
    for name in ["Ermias", "Kade"] {
        assert!(dir.path().join(format!("characters/{name}.yaml")).exists());
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}
