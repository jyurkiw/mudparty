//! Selling through the banker (#100, design §15.6), the whole way on the stock world's
//! Newhaven: an item's sell order has its member give it to the party's banker, who sells
//! it, at its own (charm's) price, in a shop that buys it.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Order, Server, compile_places};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

/// Newhaven's weapons shop, which sells (and so buys) a club.
const WEAPONS: u32 = 2141;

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
    for name in ["Ermias", "Kaelen"] {
        fs::write(
            dir.join(format!("characters/{name}.yaml")),
            format!(
                "schema: 1\nname: {name}\nlogin:\n  account: {name}\nautomation: {{ combat: false, rest: false }}\n"
            ),
        )
        .unwrap();
    }
    fs::write(
        dir.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n  Kaelen: \"kaelen1\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("parties")).unwrap();
    fs::write(
        dir.join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Ermias, Kaelen]\nmoney:\n  banker: Ermias\n",
    )
    .unwrap();
    compile_places(dir, Some("newhaven")).unwrap();
}

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let at = |name: &str| StockChar {
        room: WEAPONS,
        ..StockChar::new(name, "Warrior")
    };
    let mut kaelen = at("Kaelen");
    kaelen.silver = 500;
    let sm = StockSilvermere::start(&[at("Ermias"), kaelen], false)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();
    (sm, dir, server)
}

fn card(server: &Server, name: &str) -> Card {
    server.party().into_iter().find(|c| c.name == name).unwrap()
}

fn said(server: &Server, name: &str, what: &str) -> bool {
    card(server, name).events.iter().any(|e| e.contains(what))
}

fn carries(server: &Server, name: &str, item: &str) -> bool {
    card(server, name)
        .sheet
        .inventory
        .is_some_and(|i| i.items.iter().any(|x| x.name == item))
}

async fn eventually(server: &Server, what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT * 2;
    while !ok() {
        if Instant::now() >= deadline {
            let cards: Vec<String> = ["Ermias", "Kaelen"]
                .iter()
                .map(|n| format!("{n}: {:?}", card(server, n).events))
                .collect();
            panic!("never: {what}\n{}", cards.join("\n"));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn in_game(rx: &mut broadcast::Receiver<BotEvent>, names: &[&str]) {
    let mut left: Vec<&str> = names.to_vec();
    let deadline = Instant::now() + WAIT * 2;
    while !left.is_empty() {
        let wait = deadline.saturating_duration_since(Instant::now());
        let e = timeout(wait, rx.recv())
            .await
            .unwrap_or_else(|_| panic!("never in the game: {left:?}"))
            .unwrap();
        if let BotEvent::Session {
            name,
            report: Report::State(SessionState::InGame),
        } = &e
        {
            left.retain(|n| n != name);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_s_item_is_sold_by_the_banker() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    for name in ["Ermias", "Kaelen"] {
        server.start_bot(name).unwrap();
    }
    in_game(&mut rx, &["Ermias", "Kaelen"]).await;
    // Kaelen buys a club for himself, and his sheet shows it.
    server
        .order(
            "Kaelen",
            Order::Command {
                text: "buy club".into(),
            },
        )
        .unwrap();
    server.order("Kaelen", Order::Refresh).unwrap();
    eventually(&server, "Kaelen's club", || {
        carries(&server, "Kaelen", "club")
    })
    .await;
    // The sell order: Kaelen gives it to the banker, who sells it here.
    let said_ok = server
        .order(
            "Kaelen",
            Order::Sell {
                item: "club".into(),
            },
        )
        .unwrap();
    assert!(said_ok.contains("Ermias"), "{said_ok}");
    eventually(&server, "the banker sold it", || {
        said(&server, "Ermias", "sold club for")
    })
    .await;
    eventually(&server, "Kaelen's sheet without it", || {
        !carries(&server, "Kaelen", "club")
    })
    .await;
    // Selling what isn't carried is refused at once, and with no banker nobody sells.
    assert!(
        server
            .order(
                "Kaelen",
                Order::Sell {
                    item: "long sword".into()
                }
            )
            .is_err()
    );
    server.shutdown().await;
    sm.stop().await.unwrap();
}
