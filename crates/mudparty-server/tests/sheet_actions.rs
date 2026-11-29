//! The sheet's item actions (#101, design §15): give to another member, equip, remove, drop
//! and sell, each an order through the bot's pacing, the sheet read again after it. On the
//! stock world's Newhaven weapons shop, which sells (and buys) clubs.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, ItemAction, Order, Server, compile_places};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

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
    for name in ["Ermias", "Kaelen", "Mira"] {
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
        "accounts:\n  Ermias: \"ermias1\"\n  Kaelen: \"kaelen1\"\n  Mira: \"mira1\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("parties")).unwrap();
    // A banker that keeps the members' coins: Kaelen's silver stays his to shop with.
    fs::write(
        dir.join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Ermias, Kaelen, Mira]\nmoney:\n  banker: Ermias\n  keep: 50 gold\n",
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
    let sm = StockSilvermere::start(&[at("Ermias"), kaelen, at("Mira")], false)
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

/// `Some(place)` when `name`'s sheet shows `item` (the place it's worn, if it is).
fn item(server: &Server, name: &str, item: &str) -> Option<Option<String>> {
    card(server, name)
        .sheet
        .inventory?
        .items
        .into_iter()
        .find(|x| x.name == item)
        .map(|x| x.place)
}

fn said(server: &Server, name: &str, what: &str) -> bool {
    card(server, name).events.iter().any(|e| e.contains(what))
}

async fn eventually(server: &Server, what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT * 2;
    while !ok() {
        if Instant::now() >= deadline {
            let cards: Vec<String> = ["Ermias", "Kaelen", "Mira"]
                .iter()
                .map(|n| {
                    let c = card(server, n);
                    format!(
                        "{n}: items {:?} events {:?}",
                        c.sheet.inventory.map(|i| i.items),
                        c.events
                    )
                })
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

fn act(server: &Arc<Server>, who: &str, action: ItemAction, it: &str, to: Option<&str>) -> String {
    server
        .order(
            who,
            Order::Item {
                action,
                item: it.into(),
                to: to.map(str::to_owned),
            },
        )
        .unwrap_or_else(|e| panic!("{who} {action:?} {it}: {e}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn each_item_action_reaches_the_game_and_the_sheet_reads_again() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    for name in ["Ermias", "Kaelen", "Mira"] {
        server.start_bot(name).unwrap();
    }
    in_game(&mut rx, &["Ermias", "Kaelen", "Mira"]).await;
    let buy = |n: u32| {
        for _ in 0..n {
            server
                .order(
                    "Kaelen",
                    Order::Command {
                        text: "buy club".into(),
                    },
                )
                .unwrap();
        }
        server.order("Kaelen", Order::Refresh).unwrap();
    };
    buy(2);
    eventually(&server, "Kaelen's clubs", || {
        item(&server, "Kaelen", "club").is_some()
    })
    .await;
    // Equip, then remove.
    act(&server, "Kaelen", ItemAction::Equip, "club", None);
    eventually(&server, "the club in his hand", || {
        item(&server, "Kaelen", "club").is_some_and(|p| p.is_some())
            || card(&server, "Kaelen").sheet.inventory.is_some_and(|i| {
                i.items
                    .iter()
                    .any(|x| x.name == "club" && x.place.is_some())
            })
    })
    .await;
    act(&server, "Kaelen", ItemAction::Remove, "club", None);
    eventually(&server, "the club off", || {
        card(&server, "Kaelen").sheet.inventory.is_some_and(|i| {
            i.items
                .iter()
                .all(|x| x.name != "club" || x.place.is_none())
        })
    })
    .await;
    // Give one to Mira, who drops it.
    act(&server, "Kaelen", ItemAction::Give, "club", Some("Mira"));
    eventually(&server, "Mira's club", || {
        item(&server, "Mira", "club").is_some()
    })
    .await;
    act(&server, "Mira", ItemAction::Drop, "club", None);
    eventually(&server, "Mira's club dropped", || {
        item(&server, "Mira", "club").is_none() && said(&server, "Mira", "> drop club")
    })
    .await;
    // Sell the other: through the party's banker, at its price.
    let said_sell = act(&server, "Kaelen", ItemAction::Sell, "club", None);
    assert!(said_sell.contains("Ermias"), "{said_sell}");
    eventually(&server, "the banker sold it", || {
        said(&server, "Ermias", "sold club for")
    })
    .await;
    eventually(&server, "Kaelen without a club", || {
        item(&server, "Kaelen", "club").is_none()
    })
    .await;
    // What isn't carried is refused, and so is a give to nobody.
    for (action, to) in [(ItemAction::Drop, None), (ItemAction::Give, None)] {
        assert!(
            server
                .order(
                    "Kaelen",
                    Order::Item {
                        action,
                        item: "long sword".into(),
                        to: to.map(str::to_owned),
                    }
                )
                .is_err()
        );
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}
