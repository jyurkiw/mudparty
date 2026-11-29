//! The web page (design §4.2, §6.8): `GET /` serves one static page, and `/ws/ui` feeds it.
//!
//! The feed, as JSON text frames `{ "v": 1, "type": ..., ... }`:
//! - server → page `party`: every card (`members`, the main character first), the party
//!   files (`parties`: `name`, `file`, `leader`, `members`, `problems`; #132) and the
//!   running bots, on connecting and then on each change, at most four a second;
//! - page → server `order`: `{ "name": <character>, "order": <what>, ... }`, where `order`
//!   is `start`, `stop`, `toggle` (`switch`, `on`), `command` (`text`), `kill` (`target`),
//!   `wait`, `ok`, `join` (`leader`), `goto` (`room`: a key or a place, and `avoid`:
//!   places), `pause`, `resume`, `refresh`, `capture` (`id`, `line`) or `reload` (read the
//!   file again, restarting a running bot on it; #94). See [`Order`]. For a character
//!   played in MudPlay, `command` injects, as `inject` (`text`) does;
//! - page → server `order` for a party (#132, design §17.6), naming a party by its file:
//!   `party_new` (`name`), `party_rename` (`party`, `name`), `party_delete` (`party`),
//!   `party_move` (`character`, `party` or `null`), `party_leader` (`party`, `character`),
//!   `party_login` and `party_logout` (`party`). See [`PartyOrder`];
//! - server → page `result`: the answer to each order, `ok` and a `message`, with `order`
//!   naming the order it answers;
//! - server → page `captured`: a command's output for a `capture` order (`id`, `line`,
//!   `text`, `answered`), to every page, which match it by `id`;
//! - page → server `history` (`name`, `since`): the character's text history after line
//!   `since`, answered with a `history` message (`lines`: `seq`, `at`, `kind`, `text`);
//! - the character editor (#110, design §16): `edit_open` (`name`) answered by `edit`
//!   (`rev`, `config`, `yaml`, `comments`, `password_set`); `edit_check` (`name`, `yaml` or
//!   `config`) by `edit_checked` (`problems`, `findings`, `yaml`, and `config`, the parsed file for the forms or `null`); `edit_save` (`name`,
//!   `rev` or none for a new file, `yaml` or `config`, `password`) by `edit_saved` (`rev`),
//!   `edit_conflict` (`rev`, `yaml`), or `edit_checked` when refused; `edit_choices` by
//!   `choices`. A refusal is a `result` whose `order` names the message (`edit_open`, …), so
//!   the page's editor knows it as its own (#111);
//! - `/editor.js`, the editor's logic (#111), `/bars.js`, the HP and MP bars' (#96), and
//!   `/map.js`, the map's (#69), apart from the page so Node can test them;
//! - `GET /map?from=<map>/<room>&radius=<n>`: the map around a room (#69, design §18.2), the
//!   rooms laid out on a grid with their exits, names, shops and lairs, as JSON;
//! - `GET /rooms?q=<text>`: rooms matching a name or key, and `GET /room?key=<map>/<room>`:
//!   one room's details, its exits named, its shop and lair (#157);
//! - `GET /overlays`: lair clocks and each running bot's circuit, camp, rest and avoided
//!   rooms, for the map's overlays (#70);
//! - `POST /routine`: save a routine built on the map (#71): `{ name, waypoints: [{ key,
//!   command, delay, no_rest }], lairs, rest: { key, hp_below }, overwrite }`;
//! - `POST /place`: save a room as a named place, or avoid it, in its area's local places
//!   file (#158); `GET /places`: the saved names; `GET /route?from=&to=`: a walk's rooms,
//!   for the map's preview.
//!
//! There is no login, so the page is served on loopback only.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::bail;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::{Html, Response};
use axum::routing::get;
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::{BotEvent, EditInput, Order, PartyOrder, Saved, Server};
use mp_engine::Report;
use tokio::sync::broadcast::error::RecvError;

/// The page: HTML and a small script, no build step.
const PAGE: &str = include_str!("../static/index.html");
/// The character editor's logic (#111), apart from the page so Node can test it.
const EDITOR_JS: &str = include_str!("../static/editor.js");
/// The HP and MP bars' reckoning (#96), likewise.
const BARS_JS: &str = include_str!("../static/bars.js");
/// The map's reckoning (#69), likewise.
const MAP_JS: &str = include_str!("../static/map.js");

/// The least time between two `party` messages on one feed.
const THROTTLE: Duration = Duration::from_millis(250);

/// Serves the page and its feed on `addr`, which must be a loopback address. Returns the
/// address bound (for port 0, the port picked).
pub async fn serve(server: Arc<Server>, addr: SocketAddr) -> anyhow::Result<SocketAddr> {
    if !addr.ip().is_loopback() {
        bail!("the web page has no login, so it listens on loopback only, not {addr}");
    }
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let bound = listener.local_addr()?;
    let app = Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route(
            "/editor.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    EDITOR_JS,
                )
            }),
        )
        .route(
            "/bars.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    BARS_JS,
                )
            }),
        )
        .route("/map", get(map))
        .route("/rooms", get(rooms))
        .route("/place", axum::routing::post(place))
        .route(
            "/routine",
            axum::routing::post(
                |State(server): State<Arc<Server>>,
                 axum::Json(b): axum::Json<crate::BuiltRoutine>| async move {
                    let answer = match server.save_routine(&b) {
                        Ok(m) => json!({"ok": true, "message": m}),
                        Err(e) => json!({"ok": false, "message": e}),
                    };
                    axum::Json(answer).into_response()
                },
            ),
        )
        .route("/route", get(route))
        .route(
            "/places",
            get(|State(server): State<Arc<Server>>| async move {
                let list: Vec<Value> = server
                    .saved_places()
                    .into_iter()
                    .map(|(area, name, key)| json!({"area": area, "name": name, "key": key}))
                    .collect();
                axum::Json(list).into_response()
            }),
        )
        .route(
            "/overlays",
            get(|State(server): State<Arc<Server>>| async move {
                axum::Json(server.overlays()).into_response()
            }),
        )
        .route("/room", get(room))
        .route(
            "/map.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    MAP_JS,
                )
            }),
        )
        .route("/ws/ui", get(upgrade))
        .with_state(server);
    tokio::spawn(async move { axum::serve(listener, app).await });
    Ok(bound)
}

/// `GET /map?from=<map>/<room>&radius=<n>` (#69): the map around a room, as JSON.
async fn map(
    State(server): State<Arc<Server>>,
    Query(q): Query<std::collections::BTreeMap<String, String>>,
) -> Response {
    let from = q.get("from").and_then(|f| {
        let (m, r) = f.split_once('/')?;
        Some((m.trim().parse().ok()?, r.trim().parse().ok()?))
    });
    let Some(from) = from else {
        return (
            StatusCode::BAD_REQUEST,
            "from=<map>/<room>, such as from=1/2150",
        )
            .into_response();
    };
    let radius = q
        .get("radius")
        .and_then(|r| r.parse().ok())
        .unwrap_or(crate::map::RADIUS);
    match server.map(from, radius) {
        Some(view) => axum::Json(&*view).into_response(),
        None => (StatusCode::NOT_FOUND, "no game data to draw the map from").into_response(),
    }
}

/// `GET /rooms?q=<text>` (#157): rooms matching a name or a key, at most 20.
async fn rooms(
    State(server): State<Arc<Server>>,
    Query(q): Query<std::collections::BTreeMap<String, String>>,
) -> Response {
    let text = q.get("q").map(String::as_str).unwrap_or("");
    axum::Json(server.find_rooms(text, 20)).into_response()
}

/// `POST /place` (#158): `{ "action": "save", "key": "1/2141", "name": "shop" }` saves a
/// room as a named place; `{ "action": "avoid", "key": ... }` avoids it, or stops avoiding
/// it. Answers `{ "ok", "message", "avoided" }`.
async fn place(State(server): State<Arc<Server>>, axum::Json(body): axum::Json<Value>) -> Response {
    let key = body["key"].as_str().and_then(|f| {
        let (m, r) = f.split_once('/')?;
        Some((m.trim().parse::<u32>().ok()?, r.trim().parse::<u32>().ok()?))
    });
    let Some(key) = key else {
        return axum::Json(json!({"ok": false, "message": "key=<map>/<room>"})).into_response();
    };
    let answer = match body["action"].as_str() {
        Some("save") => server
            .save_place(body["name"].as_str().unwrap_or("").trim(), key)
            .map(|m| json!({"ok": true, "message": m})),
        Some("avoid") => server.toggle_avoid(key).map(|on| {
            json!({"ok": true, "avoided": on, "message": if on { "avoided" } else { "no longer avoided" }})
        }),
        _ => Err("action is save or avoid".to_owned()),
    };
    axum::Json(answer.unwrap_or_else(|e| json!({"ok": false, "message": e}))).into_response()
}

/// `GET /route?from=<map>/<room>&to=<map>/<room>` (#158): the rooms a walk would go through,
/// for the map's preview; `{ "rooms": [...] }` or `{ "error": ... }`.
async fn route(
    State(server): State<Arc<Server>>,
    Query(q): Query<std::collections::BTreeMap<String, String>>,
) -> Response {
    let key = |name: &str| {
        q.get(name).and_then(|f| {
            let (m, r) = f.split_once('/')?;
            Some((m.trim().parse::<u32>().ok()?, r.trim().parse::<u32>().ok()?))
        })
    };
    let (Some(from), Some(to)) = (key("from"), key("to")) else {
        return axum::Json(json!({"error": "from=<map>/<room>&to=<map>/<room>"})).into_response();
    };
    match server.route_preview(from, to) {
        Ok(rooms) => axum::Json(json!({"rooms": rooms})).into_response(),
        Err(e) => axum::Json(json!({"error": e})).into_response(),
    }
}

/// `GET /room?key=<map>/<room>` (#157): what the room details panel shows.
async fn room(
    State(server): State<Arc<Server>>,
    Query(q): Query<std::collections::BTreeMap<String, String>>,
) -> Response {
    let key = q.get("key").and_then(|f| {
        let (m, r) = f.split_once('/')?;
        Some((m.trim().parse().ok()?, r.trim().parse().ok()?))
    });
    let Some(key) = key else {
        return (StatusCode::BAD_REQUEST, "key=<map>/<room>").into_response();
    };
    match server.room_details(key) {
        Some(d) => axum::Json(d).into_response(),
        None => (StatusCode::NOT_FOUND, "no such room").into_response(),
    }
}

async fn upgrade(ws: WebSocketUpgrade, State(server): State<Arc<Server>>) -> Response {
    ws.on_upgrade(move |socket| feed(socket, server))
}

fn party(server: &Server) -> String {
    json!({
        "v": 1,
        "type": "party",
        "members": server.party(),
        "parties": server.parties(),
        "server": { "running": server.running() },
    })
    .to_string()
}

async fn feed(mut socket: WebSocket, server: Arc<Server>) {
    let mut events = server.subscribe();
    let mut changes = server.watch_party();
    changes.mark_unchanged();
    if socket
        .send(Message::Text(party(&server).into()))
        .await
        .is_err()
    {
        return;
    }
    let mut last = Instant::now();
    loop {
        tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return;
                }
                // Changes that come close together go out as one message.
                tokio::time::sleep_until(last + THROTTLE).await;
                changes.mark_unchanged();
                last = Instant::now();
                if socket.send(Message::Text(party(&server).into())).await.is_err() {
                    return;
                }
            }
            // A command's output the page asked for.
            ev = events.recv() => match ev {
                Ok(BotEvent::Session { name, report: Report::Captured(c) }) => {
                    let out = json!({
                        "v": 1, "type": "captured", "name": name, "id": c.id,
                        "line": c.line, "text": c.text, "answered": c.answered,
                    });
                    if socket.send(Message::Text(out.to_string().into())).await.is_err() {
                        return;
                    }
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => {
                    let reply = handle(&server, &t);
                    if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                        return;
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {}
            }
        }
    }
}

/// A message of `kind` for `name`, with `body`'s fields.
fn edit_json(kind: &str, name: &str, body: &impl serde::Serialize) -> Value {
    let mut v = serde_json::to_value(body).unwrap_or_else(|_| json!({}));
    if let Value::Object(m) = &mut v {
        m.insert("v".into(), json!(1));
        m.insert("type".into(), json!(kind));
        m.insert("name".into(), json!(name));
    }
    v
}

/// The editor's change: the YAML tab's `yaml`, or the forms' `config`.
fn edit_input(msg: &serde_json::Map<String, Value>) -> Result<EditInput, String> {
    if let Some(y) = msg.get("yaml").and_then(Value::as_str) {
        return Ok(EditInput::Yaml(y.to_owned()));
    }
    match msg.get("config") {
        Some(c @ Value::Object(_)) => Ok(EditInput::Config(c.clone())),
        _ => Err("a change needs `yaml` or `config`".into()),
    }
}

/// One message from the page; returns the `result` to send back.
fn handle(server: &Arc<Server>, text: &str) -> Value {
    let result = |name: &str, r: Result<String, String>| {
        let (ok, message) = match r {
            Ok(m) => (true, m),
            Err(m) => (false, m),
        };
        json!({"v": 1, "type": "result", "name": name, "ok": ok, "message": message})
    };
    let Ok(Value::Object(mut msg)) = serde_json::from_str::<Value>(text) else {
        return result("", Err("not a JSON object".into()));
    };
    let name = msg
        .remove("name")
        .and_then(|n| n.as_str().map(str::to_owned))
        .unwrap_or_default();
    if msg.remove("v") != Some(json!(1)) {
        return result(&name, Err("unknown version; this server speaks v 1".into()));
    }
    // An editor message's refusal says which message it answers, so the page's editor
    // knows it's its own (#111).
    let edit_refused = |kind: &str, why: String| json!({"v": 1, "type": "result", "name": name, "ok": false, "order": kind, "message": why});
    match msg.remove("type").as_ref().and_then(Value::as_str) {
        Some("order") => {}
        // The character editor (#110, design §16).
        Some("edit_open") => {
            return match server.edit_open(&name) {
                Ok(o) => edit_json("edit", &name, &o),
                Err(e) => edit_refused("edit_open", e),
            };
        }
        Some("edit_check") => {
            return match edit_input(&msg).and_then(|i| server.edit_check(&name, i)) {
                Ok(c) => edit_json("edit_checked", &name, &c),
                Err(e) => edit_refused("edit_check", e),
            };
        }
        Some("edit_save") => {
            let rev = msg.get("rev").and_then(Value::as_str);
            let password = msg
                .get("password")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty());
            return match edit_input(&msg).and_then(|i| server.edit_save(&name, rev, i, password)) {
                Ok(Saved::Ok { rev }) => {
                    json!({"v": 1, "type": "edit_saved", "name": name, "rev": rev})
                }
                Ok(Saved::Conflict { rev, yaml }) => {
                    json!({"v": 1, "type": "edit_conflict", "name": name, "rev": rev, "yaml": yaml})
                }
                Ok(Saved::Refused(c)) => edit_json("edit_checked", &name, &c),
                Err(e) => edit_refused("edit_save", e),
            };
        }
        Some("edit_choices") => {
            return match server.edit_choices() {
                Ok(c) => edit_json("choices", &name, &c),
                Err(e) => edit_refused("edit_choices", e),
            };
        }
        // The text history after a line, for the card's History modal.
        Some("history") => {
            let since = msg.get("since").and_then(Value::as_u64).unwrap_or(0);
            return json!({
                "v": 1, "type": "history", "name": name, "lines": server.texts(&name, since),
            });
        }
        // Typing for a character played in MudPlay.
        Some("inject") => {
            let text = msg.get("text").and_then(Value::as_str).unwrap_or_default();
            return result(&name, server.inject(&name, text));
        }
        other => return result(&name, Err(format!("unknown message type {other:?}"))),
    }
    // The result names the order it answers, so the page can put it on the right control.
    let kind = msg.get("order").cloned().unwrap_or(Value::Null);
    let party = kind.as_str().is_some_and(|k| k.starts_with("party_"));
    let mut answer = if party {
        // A party order's `name` is a new party's name, not a character's.
        msg.insert("name".into(), json!(name));
        match serde_json::from_value::<PartyOrder>(Value::Object(msg)) {
            Ok(order) => result(&name, server.party_order(order)),
            Err(e) => result(&name, Err(format!("not an order: {e}"))),
        }
    } else {
        match serde_json::from_value::<Order>(Value::Object(msg)) {
            Ok(order) => result(&name, server.order(&name, order)),
            Err(e) => result(&name, Err(format!("not an order: {e}"))),
        }
    };
    answer["order"] = kind;
    answer
}
