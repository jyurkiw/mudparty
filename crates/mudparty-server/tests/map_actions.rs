//! The map's actions (#158, design §18.3) on the stock world's Newhaven: a room saved as a
//! named place is walked to by name; an avoided room, written to the local places file, is
//! kept out of by the next walk; and a run is a walk with combat off for it, put back after.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mp_engine::{Report, SessionState};
use mp_silvermere::{StockChar, StockSilvermere, WAIT};
use mudparty_server::view::Card;
use mudparty_server::{BotEvent, Order, Server, compile_places};
use tokio::time::{Instant, timeout};

/// A hand-written local file, with a comment the edits must keep.
const LOCAL: &str = "# Our own names.\nschema: 1\narea: newhaven\naliases:\n  arena: arena-2150\n";

fn data_root(dir: &Path, sm: &StockSilvermere) {
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        dir.join("mudparty.toml"),
        format!(
            "schema = 1\nlogoff_timeout = \"5s\"\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    compile_places(dir, Some("newhaven")).unwrap();
    fs::write(dir.join("places/newhaven.local.yaml"), LOCAL).unwrap();
    fs::create_dir_all(dir.join("characters")).unwrap();
    fs::write(
        dir.join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { rest: false }\n",
    )
    .unwrap();
    fs::write(
        dir.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n",
    )
    .unwrap();
}

fn card(server: &Server) -> Card {
    server
        .party()
        .into_iter()
        .find(|c| c.name == "Ermias")
        .unwrap()
}

async fn until_walk_ends(server: &Server) -> String {
    let deadline = Instant::now() + WAIT;
    loop {
        let w = card(server).walk.unwrap_or_default();
        if w == "arrived" || w.starts_with("walk failed") {
            return w;
        }
        assert!(Instant::now() < deadline, "the walk never ended: {w}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Orders a walk, and waits for the card's walk to change from what it said before, so the
/// last walk's end isn't read as this one's. A walk refused at once (an avoided room) goes
/// straight to `walk failed`.
async fn goto(server: &Arc<Server>, room: &str, run: bool) {
    let before = card(server).walk;
    server
        .order(
            "Ermias",
            Order::Goto {
                room: room.into(),
                avoid: Vec::new(),
                run,
            },
        )
        .unwrap();
    let deadline = Instant::now() + WAIT;
    while card(server).walk == before {
        assert!(
            Instant::now() < deadline,
            "the walk to {room} never started: {before:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn go_tos_avoided_rooms_and_runs() {
    let sm = StockSilvermere::start(
        &[StockChar {
            room: 2140,
            ..StockChar::new("Ermias", "Warrior")
        }],
        false,
    )
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();
    let mut rx = server.subscribe();
    server.start_bot("Ermias").unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        let e = timeout(
            deadline.saturating_duration_since(Instant::now()),
            rx.recv(),
        )
        .await
        .expect("never in the game")
        .unwrap();
        if let BotEvent::Session {
            report: Report::State(SessionState::InGame),
            ..
        } = e
        {
            break;
        }
    }
    let local = || fs::read_to_string(dir.path().join("places/newhaven.local.yaml")).unwrap();

    // Save as Go To: the weapons shop as "shop", then walked to by that name.
    let said = server.save_place("shop", (1, 2141)).unwrap();
    assert!(said.contains("shop"), "{said}");
    assert!(
        local().contains("# Our own names."),
        "the comment kept: {}",
        local()
    );
    assert!(local().contains("  shop: weapons-shop"), "{}", local());
    assert!(
        server.save_place("my shop", (1, 2141)).is_err(),
        "not a plain name"
    );
    assert!(
        server
            .saved_places()
            .contains(&("newhaven".to_owned(), "shop".to_owned(), (1, 2141))),
        "{:?}",
        server.saved_places()
    );
    // The preview of a walk: the rooms it goes through, the destination last.
    let preview = server.route_preview((1, 2140), (1, 2150)).unwrap();
    assert_eq!(preview.last(), Some(&(1, 2150)), "{preview:?}");
    assert!(preview.len() > 1);
    goto(&server, "shop", false).await;
    assert_eq!(until_walk_ends(&server).await, "arrived");
    assert_eq!(card(&server).room.unwrap().room, 2141);

    // Avoid this room: the armour shop; a walk into it now has no way in.
    assert!(server.toggle_avoid((1, 2142)).unwrap(), "now avoided");
    assert!(local().contains("avoid:\n  - armour-shop"), "{}", local());
    let refused = server.route_preview((1, 2141), (1, 2142)).unwrap_err();
    assert!(refused.contains("avoided"), "{refused}");
    goto(&server, "1/2142", false).await;
    let end = until_walk_ends(&server).await;
    assert!(end.contains("is avoided"), "{end}");
    // Taken off again, and the walk goes.
    assert!(
        !server.toggle_avoid((1, 2142)).unwrap(),
        "no longer avoided"
    );
    goto(&server, "1/2142", false).await;
    assert_eq!(until_walk_ends(&server).await, "arrived");

    // Run: combat off for the walk, and back on after.
    assert!(card(&server).automation.combat);
    goto(&server, "1/2150", true).await;
    let deadline = Instant::now() + WAIT;
    let mut off_while_walking = false;
    loop {
        let c = card(&server);
        if c.walk.as_deref().is_some_and(|w| w.starts_with("walking")) && !c.automation.combat {
            off_while_walking = true;
        }
        if c.walk.as_deref() == Some("arrived") {
            break;
        }
        assert!(Instant::now() < deadline, "never arrived: {:?}", c.walk);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(off_while_walking, "combat was off while it ran");
    let deadline = Instant::now() + WAIT;
    while !card(&server).automation.combat {
        assert!(Instant::now() < deadline, "combat never came back on");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    server.shutdown().await;
    sm.stop().await.unwrap();
}
