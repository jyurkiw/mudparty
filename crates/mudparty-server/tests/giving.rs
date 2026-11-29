//! Giving to the banker (#98, design §15.4), the whole way on the stock world: two members
//! give their coins to the party's banker by themselves, highest coin first, until it can
//! carry no more; then they stop, holding the rest, and the banker's card shows it full.
//! And the page's order sends money the other way.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Order, Server};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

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
        // No combat and no party join: only the giving is under test.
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
    fs::write(
        dir.join("parties/main.yaml"),
        "schema: 1\nname: main\nmembers: [Ermias, Kaelen, Mira]\nmoney:\n  banker: Ermias\n",
    )
    .unwrap();
}

/// Each member carries more silver than the banker can take from both.
const SILVER: u32 = 6_000;

async fn server() -> (StockSilvermere, tempfile::TempDir, Arc<Server>) {
    let mut kaelen = StockChar::new("Kaelen", "Warrior");
    kaelen.silver = SILVER;
    let mut mira = StockChar::new("Mira", "Warrior");
    mira.silver = SILVER;
    let sm = StockSilvermere::start(&[StockChar::new("Ermias", "Warrior"), kaelen, mira], false)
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

async fn eventually(what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT * 2;
    while !ok() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn silver(server: &Server, name: &str) -> u64 {
    card(server, name)
        .sheet
        .inventory
        .map(|i| i.coins.silver)
        .unwrap_or(0)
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
async fn two_members_give_their_coins_to_the_banker_until_it_s_full() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    for name in ["Ermias", "Kaelen", "Mira"] {
        server.start_bot(name).unwrap();
    }
    in_game(&mut rx, &["Ermias", "Kaelen", "Mira"]).await;
    // Both members gave, by themselves.
    eventually("both members gave silver", || {
        ["Kaelen", "Mira"].iter().all(|n| {
            card(&server, n)
                .events
                .iter()
                .any(|e| e.contains("gave Ermias") && e.contains("silver"))
        })
    })
    .await;
    // Until the banker is full: its sheet shows no room, and the members hold the rest.
    eventually("the banker full", || {
        card(&server, "Ermias")
            .sheet
            .coins_room
            .is_some_and(|r| r < 3)
    })
    .await;
    // Every sheet read again after the last give: the coins add up, nothing lost.
    let held = || silver(&server, "Kaelen") + silver(&server, "Mira");
    eventually("the sheets add up", || {
        silver(&server, "Ermias") + held() == u64::from(SILVER) * 2
            && held() < u64::from(SILVER) * 2
    })
    .await;
    assert!(silver(&server, "Ermias") > 0, "the banker took some");
    assert!(held() > 0, "the members kept what it couldn't carry");
    // And they stop. A member learns the banker is full by trying (unless the banker's
    // sheet said so first), so each may try once more with what it holds; then it's quiet.
    let mut rx = server.subscribe();
    let mut tries = Vec::new();
    loop {
        let next = timeout(Duration::from_secs(4), async {
            loop {
                if let Ok(BotEvent::Session {
                    name,
                    report: Report::Sent(line),
                }) = rx.recv().await
                    && line.starts_with("give ")
                {
                    return (name, line);
                }
            }
        })
        .await;
        match next {
            Ok(give) => tries.push(give),
            Err(_) => break,
        }
        assert!(tries.len() <= 2, "still giving: {tries:?}");
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}

// The page's order: money sent the other way, for a training fee say.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_sends_money_to_a_member() {
    let (sm, _dir, server) = server().await;
    let mut rx = server.subscribe();
    server.start_bot("Kaelen").unwrap();
    server.start_bot("Mira").unwrap();
    in_game(&mut rx, &["Kaelen", "Mira"]).await;
    // Not a party member's banker here: Ermias isn't on, so nobody gives by itself.
    let said = server
        .order(
            "Kaelen",
            Order::GiveMoney {
                to: "Mira".into(),
                amount: "25 silver".into(),
            },
        )
        .unwrap();
    assert!(said.contains("25 silver"), "{said}");
    eventually("Mira got 25 silver", || {
        card(&server, "Kaelen")
            .events
            .iter()
            .any(|e| e.contains("gave Mira 25 silver"))
    })
    .await;
    // Money that doesn't read is refused.
    assert!(
        server
            .order(
                "Kaelen",
                Order::GiveMoney {
                    to: "Mira".into(),
                    amount: "lots".into()
                }
            )
            .is_err()
    );
    server.shutdown().await;
    sm.stop().await.unwrap();
}
