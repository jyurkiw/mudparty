//! The banker's shopping (#100, design §15.6), the whole way on the stock world's Newhaven:
//! the party's banker buys a club for Kaelen in the weapons shop and a padded vest for Mira
//! in the armour shop, at its own price, by itself on coming into each; it gives each its
//! gear, and they put it on.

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

/// Newhaven's weapons shop; the armour shop is two rooms south of it.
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
    let gear = [
        ("Ermias", ""),
        ("Kaelen", "gear:\n  - { item: club, use: wield }\n"),
        ("Mira", "gear:\n  - { item: padded vest, use: wear }\n"),
    ];
    for (name, gear) in gear {
        fs::write(
            dir.join(format!("characters/{name}.yaml")),
            format!(
                "schema: 1\nname: {name}\nlogin:\n  account: {name}\nautomation: {{ combat: false, rest: false }}\n{gear}"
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
    fs::write(
        dir.join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Ermias, Kaelen, Mira]\nmoney:\n  banker: Ermias\n",
    )
    .unwrap();
    compile_places(dir, Some("newhaven")).unwrap();
}

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let at = |name: &str| StockChar {
        room: WEAPONS,
        ..StockChar::new(name, "Warrior")
    };
    let mut ermias = at("Ermias");
    ermias.silver = 500;
    let sm = StockSilvermere::start(&[ermias, at("Kaelen"), at("Mira")], false)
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

async fn eventually(server: &Server, what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT * 2;
    while !ok() {
        if Instant::now() >= deadline {
            let cards: Vec<String> = ["Ermias", "Kaelen", "Mira"]
                .iter()
                .map(|n| {
                    let c = card(server, n);
                    format!("{n}: room {:?} events {:?}", c.room, c.events)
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

#[tokio::test(flavor = "multi_thread")]
async fn the_banker_buys_each_member_s_gear_and_they_put_it_on() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    for name in ["Ermias", "Kaelen", "Mira"] {
        server.start_bot(name).unwrap();
    }
    in_game(&mut rx, &["Ermias", "Kaelen", "Mira"]).await;
    // In the weapons shop: the club, given to Kaelen, who wields it.
    eventually(&server, "Kaelen's club", || {
        said(&server, "Ermias", "gave Kaelen club")
    })
    .await;
    eventually(&server, "Kaelen wields it", || {
        said(&server, "Kaelen", "put on club")
    })
    .await;
    // Mira's vest isn't sold here.
    assert!(!said(&server, "Ermias", "padded vest"));
    // To the armour shop: the members follow the banker, their party's leader.
    server
        .order(
            "Ermias",
            Order::Goto {
                room: "1/2142".into(),
                avoid: Vec::new(),
                run: false,
            },
        )
        .unwrap();
    eventually(&server, "Mira's vest", || {
        said(&server, "Ermias", "gave Mira padded vest")
    })
    .await;
    eventually(&server, "Mira wears it", || {
        said(&server, "Mira", "put on padded vest")
    })
    .await;
    // The sheets read again show them in use.
    eventually(&server, "the sheets show the gear", || {
        let worn = |n: &str, item: &str| {
            card(&server, n)
                .sheet
                .inventory
                .is_some_and(|i| i.items.iter().any(|x| x.name == item && x.place.is_some()))
        };
        worn("Kaelen", "club") && worn("Mira", "padded vest")
    })
    .await;
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_banker_takes_the_shop_order() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    server.start_bot("Kaelen").unwrap();
    in_game(&mut rx, &["Kaelen"]).await;
    let refused = server.order("Kaelen", Order::Shop).unwrap_err();
    assert!(refused.contains("banker"), "{refused}");
    server.shutdown().await;
    sm.stop().await.unwrap();
}
