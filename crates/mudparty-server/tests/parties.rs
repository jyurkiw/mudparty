//! Party files on the server (#132, design §17.4, §17.6): `parties/<file>.yaml`, written by
//! the page's party orders and read by the server, which watches them; a member's leader
//! from its party's file; and logging in and out by party. On the stock world.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use mp_config::{PartyFile, load_party};
use mp_engine::{PartyState, Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, PartyOrder, PartyView, Server, web};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

/// Ermias and Kaelen can log in; Mira has no password; Raijin is the main character.
fn data_root(dir: &Path, sm: &StockSilvermere) {
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        dir.join("mudparty.toml"),
        format!(
            "schema = 1\nmain_character = \"Raijin\"\nlogoff_timeout = \"10s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.join("characters")).unwrap();
    for name in ["Ermias", "Kaelen", "Mira"] {
        fs::write(
            dir.join(format!("characters/{name}.yaml")),
            format!(
                "schema: 1\nname: {name}\nlogin:\n  account: {name}\nautomation:\n  combat: false\n"
            ),
        )
        .unwrap();
    }
    fs::write(
        dir.join("characters/Raijin.yaml"),
        "schema: 1\nname: Raijin\n",
    )
    .unwrap();
    fs::write(
        dir.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n  Kaelen: \"kaelen1\"\n",
    )
    .unwrap();
}

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let sm = StockSilvermere::start(
        &[
            StockChar::new("Ermias", "Warrior"),
            StockChar::new("Kaelen", "Warrior"),
        ],
        false,
    )
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();
    (sm, dir, server)
}

fn order(server: &Arc<Server>, o: Value) -> Result<String, String> {
    let o: PartyOrder = serde_json::from_value(o).unwrap();
    server.party_order(o)
}

fn file(dir: &Path, stem: &str) -> PartyFile {
    load_party(&dir.join(format!("parties/{stem}.yaml")))
        .unwrap()
        .value
}

fn party(server: &Server, stem: &str) -> PartyView {
    server
        .parties()
        .into_iter()
        .find(|p| p.file == stem)
        .unwrap_or_else(|| panic!("no party {stem} in {:?}", server.parties()))
}

fn card(server: &Server, name: &str) -> Card {
    server.party().into_iter().find(|c| c.name == name).unwrap()
}

/// Waits for the server to see a change made on disk by hand.
async fn eventually(what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !ok() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_party_is_an_empty_file_named_after_it() {
    let (sm, dir, server) = server().await;
    assert!(server.parties().is_empty());
    order(&server, json!({"order": "party_new", "name": "Arena crew"})).unwrap();
    let f = file(dir.path(), "arena-crew");
    assert_eq!((f.name.as_str(), f.members.len()), ("Arena crew", 0));
    let p = party(&server, "arena-crew");
    assert_eq!(p.name, "Arena crew");
    assert!(p.members.is_empty() && p.leader.is_none() && p.problems.is_empty());
    // Two names that make the same file, and names that make none.
    let e = order(
        &server,
        json!({"order": "party_new", "name": "arena  Crew"}),
    )
    .unwrap_err();
    assert!(e.contains("Arena crew"), "{e}");
    assert!(order(&server, json!({"order": "party_new", "name": "a/b"})).is_err());
    assert!(order(&server, json!({"order": "party_new", "name": " "})).is_err());
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_character_moves_into_a_party_out_of_any_other() {
    let (sm, dir, server) = server().await;
    order(&server, json!({"order": "party_new", "name": "Arena crew"})).unwrap();
    order(&server, json!({"order": "party_new", "name": "Healers"})).unwrap();
    let mv = |c: &str, p: Value| {
        order(
            &server,
            json!({"order": "party_move", "character": c, "party": p}),
        )
    };
    mv("Ermias", json!("arena-crew")).unwrap();
    mv("Kaelen", json!("arena-crew")).unwrap();
    assert_eq!(file(dir.path(), "arena-crew").members, ["Ermias", "Kaelen"]);
    assert_eq!(
        card(&server, "Kaelen").party_file.as_deref(),
        Some("arena-crew")
    );
    // Into another party: out of the first.
    mv("Kaelen", json!("healers")).unwrap();
    assert_eq!(file(dir.path(), "arena-crew").members, ["Ermias"]);
    assert_eq!(file(dir.path(), "healers").members, ["Kaelen"]);
    assert_eq!(
        card(&server, "Kaelen").party_file.as_deref(),
        Some("healers")
    );
    // Where it already is: nothing changes.
    let same = mv("Kaelen", json!("healers")).unwrap();
    assert!(same.contains("already"), "{same}");
    // Into the pool: out of every party.
    mv("Kaelen", Value::Null).unwrap();
    assert!(file(dir.path(), "healers").members.is_empty());
    assert_eq!(card(&server, "Kaelen").party_file, None);
    // The main character may lead a party; a name with no file may not join one.
    mv("Raijin", json!("healers")).unwrap();
    assert!(mv("Nobody", json!("healers")).is_err());
    assert!(mv("Mira", json!("no-such-party")).is_err());
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_is_made_the_leader() {
    let (sm, dir, server) = server().await;
    order(&server, json!({"order": "party_new", "name": "Arena crew"})).unwrap();
    for c in ["Ermias", "Kaelen"] {
        order(
            &server,
            json!({"order": "party_move", "character": c, "party": "arena-crew"}),
        )
        .unwrap();
    }
    assert_eq!(
        party(&server, "arena-crew").leader.as_deref(),
        Some("Ermias"),
        "the first"
    );
    order(
        &server,
        json!({"order": "party_leader", "party": "arena-crew", "character": "Kaelen"}),
    )
    .unwrap();
    assert_eq!(
        file(dir.path(), "arena-crew").leader.as_deref(),
        Some("Kaelen")
    );
    assert_eq!(
        party(&server, "arena-crew").leader.as_deref(),
        Some("Kaelen")
    );
    // Only a member leads.
    assert!(
        order(
            &server,
            json!({"order": "party_leader", "party": "arena-crew", "character": "Mira"})
        )
        .is_err()
    );
    // A leader who leaves leaves the lead to the first member.
    order(
        &server,
        json!({"order": "party_move", "character": "Kaelen", "party": null}),
    )
    .unwrap();
    assert_eq!(file(dir.path(), "arena-crew").leader, None);
    assert_eq!(
        party(&server, "arena-crew").leader.as_deref(),
        Some("Ermias")
    );
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_party_is_renamed_and_deleted() {
    let (sm, dir, server) = server().await;
    order(&server, json!({"order": "party_new", "name": "Arena crew"})).unwrap();
    order(&server, json!({"order": "party_new", "name": "Healers"})).unwrap();
    order(
        &server,
        json!({"order": "party_move", "character": "Ermias", "party": "arena-crew"}),
    )
    .unwrap();
    order(
        &server,
        json!({"order": "party_rename", "party": "arena-crew", "name": "Night shift"}),
    )
    .unwrap();
    assert!(!dir.path().join("parties/arena-crew.yaml").exists());
    let f = file(dir.path(), "night-shift");
    assert_eq!(
        (f.name.as_str(), f.members.clone()),
        ("Night shift", vec!["Ermias".to_owned()])
    );
    assert_eq!(
        card(&server, "Ermias").party_file.as_deref(),
        Some("night-shift")
    );
    // The same file under a new spelling; and another party's file.
    order(
        &server,
        json!({"order": "party_rename", "party": "night-shift", "name": "Night Shift"}),
    )
    .unwrap();
    assert_eq!(file(dir.path(), "night-shift").name, "Night Shift");
    assert!(
        order(
            &server,
            json!({"order": "party_rename", "party": "night-shift", "name": "healers"})
        )
        .is_err()
    );
    // Deleting puts its members back in the pool.
    order(
        &server,
        json!({"order": "party_delete", "party": "night-shift"}),
    )
    .unwrap();
    assert!(!dir.path().join("parties/night-shift.yaml").exists());
    assert_eq!(card(&server, "Ermias").party_file, None);
    assert!(
        order(
            &server,
            json!({"order": "party_delete", "party": "night-shift"})
        )
        .is_err()
    );
    // A party is a file in parties/, and nothing outside it.
    let e = order(
        &server,
        json!({"order": "party_delete", "party": "../characters/Ermias"}),
    )
    .unwrap_err();
    assert!(e.contains("no party"), "{e}");
    assert!(dir.path().join("characters/Ermias.yaml").exists());
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_party_file_written_by_hand_shows_with_its_problems() {
    let (sm, dir, server) = server().await;
    fs::write(
        dir.path().join("parties/arena-crew.yaml"),
        "# by hand\nschema: 1\nname: Arena crew\nleader: Mira\nmembers: [Ermias, Ghost]\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("parties/b-team.yaml"),
        "schema: 1\nname: Second team\nmembers: [Ermias, Kaelen]\n",
    )
    .unwrap();
    eventually("both parties show", || server.parties().len() == 2).await;
    let a = party(&server, "arena-crew");
    assert!(
        a.problems.iter().any(|p| p.contains("Ghost")),
        "{:?}",
        a.problems
    );
    assert!(
        a.problems.iter().any(|p| p.contains("Mira")),
        "{:?}",
        a.problems
    );
    let b = party(&server, "b-team");
    assert!(
        b.problems
            .iter()
            .any(|p| p.contains("Ermias") && p.contains("Arena crew")),
        "{:?}",
        b.problems
    );
    assert!(
        b.problems.iter().any(|p| p.contains("second-team")),
        "{:?}",
        b.problems
    );
    // Ermias stays in the first by file name.
    assert_eq!(
        card(&server, "Ermias").party_file.as_deref(),
        Some("arena-crew")
    );
    assert_eq!(
        card(&server, "Kaelen").party_file.as_deref(),
        Some("b-team")
    );
    // A file that doesn't read is shown with why.
    fs::write(
        dir.path().join("parties/broken.yaml"),
        "schema: 1\nname: [\n",
    )
    .unwrap();
    eventually("the broken file shows", || server.parties().len() == 3).await;
    assert!(!party(&server, "broken").problems.is_empty());
    // And one removed by hand goes.
    fs::remove_file(dir.path().join("parties/broken.yaml")).unwrap();
    eventually("the removed file goes", || server.parties().len() == 2).await;
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// Two pages open at once: an order reads the file from disk, so it keeps what the other
// wrote even before the server has seen it.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_reads_the_files_on_disk_first() {
    let (sm, dir, server) = server().await;
    order(&server, json!({"order": "party_new", "name": "Arena crew"})).unwrap();
    fs::write(
        dir.path().join("parties/arena-crew.yaml"),
        "schema: 1\nname: Arena crew\nmembers: [Mira]\n",
    )
    .unwrap();
    order(
        &server,
        json!({"order": "party_move", "character": "Ermias", "party": "arena-crew"}),
    )
    .unwrap();
    assert_eq!(file(dir.path(), "arena-crew").members, ["Mira", "Ermias"]);
    server.shutdown().await;
    sm.stop().await.unwrap();
}

/// The feed's next text message.
async fn text(ws: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    loop {
        let msg = timeout(WAIT, ws.next()).await.unwrap().unwrap().unwrap();
        if let Message::Text(t) = msg {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_feed_carries_the_parties_and_takes_party_orders() {
    let (sm, _dir, server) = server().await;
    let addr = web::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws/ui")).await.unwrap();
    let first = text(&mut ws).await;
    assert_eq!(first["type"], "party");
    assert_eq!(first["parties"], json!([]));
    let msg = json!({"v": 1, "type": "order", "order": "party_new", "name": "Arena crew"});
    ws.send(Message::Text(msg.to_string().into()))
        .await
        .unwrap();
    let mut saw_result = false;
    let mut saw_party = false;
    while !(saw_result && saw_party) {
        let v = text(&mut ws).await;
        if v["type"] == "result" {
            assert_eq!(
                (&v["ok"], &v["order"]),
                (&json!(true), &json!("party_new")),
                "{v}"
            );
            saw_result = true;
        }
        if v["type"] == "party" && v["parties"][0]["file"] == "arena-crew" {
            assert_eq!(v["parties"][0]["name"], "Arena crew");
            saw_party = true;
        }
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}

async fn until(
    rx: &mut broadcast::Receiver<BotEvent>,
    what: &str,
    want: impl Fn(&BotEvent) -> bool,
) {
    let deadline = Instant::now() + WAIT;
    loop {
        let wait = deadline.saturating_duration_since(Instant::now());
        let Ok(Ok(e)) = timeout(wait, rx.recv()).await else {
            panic!("never {what}");
        };
        if want(&e) {
            return;
        }
    }
}

fn is(name: &'static str, want: Report) -> impl Fn(&BotEvent) -> bool {
    move |e| matches!(e, BotEvent::Session { name: n, report } if n == name && *report == want)
}

// The members join the leader the party file names, though their own files name none, and
// the leader invites them though its `remote.allow` doesn't list them.
#[tokio::test(flavor = "multi_thread")]
async fn a_party_logs_in_and_the_members_join_its_leader() {
    let (sm, _dir, server) = server().await;
    order(&server, json!({"order": "party_new", "name": "Arena crew"})).unwrap();
    for c in ["Kaelen", "Ermias", "Mira"] {
        order(
            &server,
            json!({"order": "party_move", "character": c, "party": "arena-crew"}),
        )
        .unwrap();
    }
    order(
        &server,
        json!({"order": "party_leader", "party": "arena-crew", "character": "Ermias"}),
    )
    .unwrap();
    let mut rx = server.subscribe();
    let said = order(
        &server,
        json!({"order": "party_login", "party": "arena-crew"}),
    )
    .unwrap();
    assert!(said.contains("Ermias, Kaelen"), "the leader first: {said}");
    assert!(said.contains("Mira"), "and who couldn't, with why: {said}");
    until(
        &mut rx,
        "Kaelen followed Ermias",
        is("Kaelen", Report::Party(PartyState::Following)),
    )
    .await;
    assert!(card(&server, "Ermias").in_play && card(&server, "Kaelen").in_play);
    // Each card says whom its session joined, and whom it would join at its next login
    // (#133): moved while it plays, it takes the change only then.
    let k = card(&server, "Kaelen");
    assert_eq!(
        (k.session_leader.as_deref(), k.next_leader.as_deref()),
        (Some("Ermias"), Some("Ermias"))
    );
    let e = card(&server, "Ermias");
    assert_eq!(
        (e.session_leader.as_deref(), e.next_leader.as_deref()),
        (None, None)
    );
    order(
        &server,
        json!({"order": "party_move", "character": "Kaelen", "party": null}),
    )
    .unwrap();
    let k = card(&server, "Kaelen");
    assert_eq!(
        (k.session_leader.as_deref(), k.next_leader.as_deref()),
        (Some("Ermias"), None)
    );
    order(
        &server,
        json!({"order": "party_move", "character": "Kaelen", "party": "arena-crew"}),
    )
    .unwrap();
    // Once everyone is in, there's nobody left to log in.
    assert!(
        order(
            &server,
            json!({"order": "party_login", "party": "arena-crew"})
        )
        .is_err()
    );
    order(
        &server,
        json!({"order": "party_logout", "party": "arena-crew"}),
    )
    .unwrap();
    for name in ["Kaelen", "Ermias"] {
        until(&mut rx, "logged off", move |e| {
            matches!(e, BotEvent::Session { name: n, report: Report::State(SessionState::Offline(_)) } if n == name)
        })
        .await;
    }
    eventually("nobody runs", || server.running().is_empty()).await;
    assert!(
        order(
            &server,
            json!({"order": "party_logout", "party": "arena-crew"})
        )
        .is_err()
    );
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// The party's money (#97, design §15.2): the banker named in its file, a banker who isn't a
// member shown as a problem (and by `check`), and a party order keeping the money settings
// when it rewrites the file.
#[tokio::test(flavor = "multi_thread")]
async fn a_party_names_its_banker() {
    let (sm, dir, server) = server().await;
    fs::create_dir_all(dir.path().join("parties")).unwrap();
    fs::write(
        dir.path().join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Ermias, Kaelen]\nmoney:\n  banker: Kaelen\n  banker_keeps: 5 gold\n",
    )
    .unwrap();
    eventually("the party read", || {
        server.parties().iter().any(|p| p.file == "main")
    })
    .await;
    let p = party(&server, "main");
    let b = p.banker.as_ref().expect("a banker");
    assert_eq!(b.name, "Kaelen");
    assert!(b.why.contains("named"), "{}", b.why);
    assert_eq!(p.money.as_ref().unwrap().banker_keeps.0, 500);
    // A party order rewrites the file, and keeps the money.
    order(
        &server,
        json!({"order": "party_leader", "party": "main", "character": "Kaelen"}),
    )
    .unwrap();
    assert_eq!(file(dir.path(), "main").money.unwrap().banker_keeps.0, 500);
    // A banker who isn't a member.
    fs::write(
        dir.path().join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Ermias, Kaelen]\nmoney: { banker: Mira }\n",
    )
    .unwrap();
    eventually("the banker problem", || {
        party(&server, "main")
            .problems
            .iter()
            .any(|p| p.contains("Mira"))
    })
    .await;
    assert!(party(&server, "main").banker.is_none());
    let checked =
        mudparty_server::check(dir.path(), &dir.path().join("parties/main.yaml"), None).unwrap();
    assert!(
        checked.problems.iter().any(|p| p.contains("banker")),
        "{:?}",
        checked.problems
    );
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// `highest_charm`: the member whose sheet shows the most charm, once sheets are read.
#[tokio::test(flavor = "multi_thread")]
async fn the_most_charming_member_banks() {
    let (sm, dir, server) = server().await;
    fs::create_dir_all(dir.path().join("parties")).unwrap();
    fs::write(
        dir.path().join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Kaelen, Ermias]\nmoney: { banker: highest_charm }\n",
    )
    .unwrap();
    eventually("the party read", || {
        server.parties().iter().any(|p| p.file == "main")
    })
    .await;
    assert!(
        party(&server, "main").banker.is_none(),
        "nobody's sheet is read yet"
    );
    server.start_bot("Ermias").unwrap();
    server.start_bot("Kaelen").unwrap();
    eventually("both sheets read", || {
        card(&server, "Ermias").sheet.status.is_some()
            && card(&server, "Kaelen").sheet.status.is_some()
    })
    .await;
    let ermias = card(&server, "Ermias").sheet.status.unwrap().charm.value;
    let kaelen = card(&server, "Kaelen").sheet.status.unwrap().charm.value;
    let want = if ermias > kaelen { "Ermias" } else { "Kaelen" };
    let b = party(&server, "main").banker.expect("a banker");
    assert_eq!(b.name, want, "Ermias {ermias}, Kaelen {kaelen}");
    assert!(b.why.contains("charm"), "{}", b.why);
    server.shutdown().await;
    sm.stop().await.unwrap();
}
