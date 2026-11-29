//! The map's layout through the server (#69, design §18.2), on the stock world's Newhaven:
//! the rooms around the village entrance, each where its exits put it, with the shops the
//! compiled room files name; and `GET /map` gives the same as JSON.

use std::fs;
use std::path::Path;

use mp_silvermere::StockSilvermere;
use mudparty_server::{Server, compile_places, web};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Newhaven's village entrance: the weapons shop north, the armour shop south.
const ENTRANCE: (u32, u32) = (1, 2140);

fn data_root(dir: &Path, sm: &StockSilvermere) {
    let db = sm.db_path().display().to_string().replace('\\', "/");
    let port = sm.telnet_addr().port();
    fs::write(
        dir.join("mudparty.toml"),
        format!(
            "schema = 1\n[game]\nhost = \"127.0.0.1\"\nport = {port}\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    compile_places(dir, Some("newhaven")).unwrap();
    // The cave bear's Small Cavern, a lair, is in the dungeon beside it.
    compile_places(dir, Some("dungeon")).unwrap();
}

async fn get(addr: std::net::SocketAddr, path: &str) -> (String, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    (head.lines().next().unwrap().to_owned(), body.to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn newhaven_lays_out_around_the_village_entrance() {
    let sm = StockSilvermere::start(&[], false).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();
    let view = server.map(ENTRANCE, 4).expect("the game data opened");
    let at = |room: u32| {
        view.cells
            .iter()
            .find(|c| c.cell.key == (1, room))
            .unwrap_or_else(|| panic!("room {room} not on the map"))
    };
    let entrance = at(2140);
    assert_eq!((entrance.cell.x, entrance.cell.y), (0, 0));
    assert_eq!(entrance.name.as_deref(), Some("Newhaven, Village Entrance"));
    let weapons = at(2141);
    assert_eq!(
        (weapons.cell.x, weapons.cell.y, weapons.cell.level),
        (0, -1, 0)
    );
    assert_eq!(weapons.shop.as_deref(), Some("specific"));
    let armour = at(2142);
    assert_eq!((armour.cell.x, armour.cell.y), (0, 1));
    // Each exit names its direction and kind, and the entrance has its four.
    let dirs: Vec<&str> = entrance.cell.exits.iter().map(|e| e.dir).collect();
    for d in ["n", "s", "se", "w"] {
        assert!(dirs.contains(&d), "{dirs:?}");
    }
    // The same over HTTP, for the page.
    let addr = web::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let (status, body) = get(addr, "/map?from=1/2140&radius=4").await;
    assert!(status.contains("200"), "{status}");
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["origin"], serde_json::json!([1, 2140]));
    assert_eq!(json["cells"].as_array().unwrap().len(), view.cells.len());
    let (status, _) = get(addr, "/map?from=nowhere").await;
    assert!(status.contains("400"), "{status}");
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_walking_bot_s_route_is_on_the_map_and_empties_on_arrival() {
    use mp_engine::{Report, SessionState};
    use mp_silvermere::{StockChar, WAIT};
    use mudparty_server::{BotEvent, Order};
    use tokio::time::{Instant, timeout};

    // Ermias at the village entrance.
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
    fs::create_dir_all(dir.path().join("characters")).unwrap();
    fs::write(
        dir.path().join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { combat: false, rest: false }\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n",
    )
    .unwrap();
    let server = Server::start(dir.path()).await.unwrap();
    let mut rx = server.subscribe();
    server.start_bot("Ermias").unwrap();
    let card = || {
        server
            .party()
            .into_iter()
            .find(|c| c.name == "Ermias")
            .unwrap()
    };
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
    // To the arena: several steps, so the route shrinks as it goes.
    server
        .order(
            "Ermias",
            Order::Goto {
                room: "1/2150".into(),
                avoid: Vec::new(),
                run: false,
            },
        )
        .unwrap();
    // Each route the card shows is the rooms still to go, the destination last, all on the
    // map around where it is.
    let mut seen = Vec::new();
    let deadline = Instant::now() + WAIT;
    loop {
        let c = card();
        if !c.route.is_empty() && seen.last() != Some(&c.route) {
            assert_eq!(c.route.last(), Some(&(1, 2150)), "{:?}", c.route);
            let room = c.room.as_ref().unwrap();
            let view = server.map((room.map, room.room), 12).unwrap();
            for k in &c.route {
                assert!(
                    view.cells.iter().any(|x| x.cell.key == *k),
                    "{k:?} of {:?} not on the map around {}/{}",
                    c.route,
                    room.map,
                    room.room
                );
            }
            seen.push(c.route.clone());
        }
        if c.walk.as_deref() == Some("arrived") {
            break;
        }
        assert!(Instant::now() < deadline, "never arrived: {:?}", c.walk);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(seen.len() >= 2, "the route shrank as it walked: {seen:?}");
    assert!(seen[0].len() > seen[seen.len() - 1].len(), "{seen:?}");
    assert!(card().route.is_empty(), "no route once arrived");
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_is_found_by_name_and_its_details_say_what_it_is() {
    let sm = StockSilvermere::start(&[], false).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();
    // Search: by part of the name, the game's every room, Newhaven's first.
    let found = server.find_rooms("weapons", 20);
    let shop = found
        .iter()
        .find(|r| r.key == (1, 2141))
        .unwrap_or_else(|| panic!("the weapons shop not found: {found:?}"));
    assert_eq!(shop.name, "Newhaven, Weapons Shop");
    assert_eq!(
        server.find_rooms("1/2150", 5)[0].key,
        (1, 2150),
        "a key finds its room"
    );
    assert!(server.find_rooms("no such room anywhere", 5).is_empty());
    // Details: exits to named rooms, and the shop with what it sells.
    let d = server.room_details((1, 2141)).unwrap();
    assert_eq!(d.name, "Newhaven, Weapons Shop");
    assert_eq!(d.area.as_deref(), Some("newhaven"));
    let south = d.exits.iter().find(|e| e.dir == "s").unwrap();
    assert_eq!(south.to, (1, 2140));
    assert_eq!(south.to_name.as_deref(), Some("Newhaven, Village Entrance"));
    let sells = &d.shop.as_ref().expect("a shop").sells;
    assert!(sells.iter().any(|s| s == "club"), "{sells:?}");
    // A lair names its monsters.
    let cavern = server.room_details((1, 2156)).unwrap();
    let lair = cavern.lair.expect("the Small Cavern is a lair");
    assert_eq!(lair.monsters, vec!["cave bear".to_owned()]);
    // Over HTTP too.
    let addr = web::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let (status, body) = get(addr, "/rooms?q=weapons").await;
    assert!(status.contains("200"), "{status}");
    let json: Value = serde_json::from_str(&body).unwrap();
    assert!(
        json.as_array()
            .unwrap()
            .iter()
            .any(|r| r["key"] == serde_json::json!([1, 2141]))
    );
    let (status, body) = get(addr, "/room?key=1/2141").await;
    assert!(status.contains("200"), "{status}");
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["name"], "Newhaven, Weapons Shop");
    server.shutdown().await;
    sm.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn overlays_give_lair_timers_and_each_running_bot_s_circuit_and_avoided_rooms() {
    use std::time::{Duration, SystemTime};

    use mp_engine::{LairClocks, Report, SessionState};
    use mp_silvermere::{StockChar, WAIT};
    use mudparty_server::BotEvent;
    use mudparty_server::history::History;
    use tokio::time::{Instant, timeout};

    let sm = StockSilvermere::start(
        &[StockChar {
            room: 2150,
            ..StockChar::new("Ermias", "Warrior")
        }],
        false,
    )
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let root = dir.path();
    fs::write(
        root.join("places/newhaven.local.yaml"),
        "schema: 1\narea: newhaven\naliases:\n  arena: arena-2150\n  bear: dungeon:small-cavern-2156\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("routines")).unwrap();
    // A circuit of the cave bear (not due for a minute, so it doesn't go yet); camp in the
    // arena; and keep out of the armour shop.
    fs::write(
        root.join("routines/bear.yaml"),
        "schema: 1\nname: bear\nplaces: newhaven\navoid:\n  rooms: [armour-shop]\ndo:\n  - circuit:\n      lairs: [bear]\n      when: { hp_at_least: 100% }\n  - camp: { at: arena }\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("characters")).unwrap();
    fs::write(
        root.join("characters/Ermias.yaml"),
        "schema: 1\nname: Ermias\nlogin:\n  account: Ermias\nautomation: { combat: false, rest: false }\nroutine: bear\n",
    )
    .unwrap();
    fs::write(
        root.join("secrets.yaml"),
        "accounts:\n  Ermias: \"ermias1\"\n",
    )
    .unwrap();
    // The cave bear was killed a minute ago; its cavern respawns in 2 minutes.
    History::open(&root.join("mudparty.sqlite"))
        .unwrap()
        .cleared((1, 2156), SystemTime::now() - Duration::from_secs(60));
    let server = Server::start(root).await.unwrap();
    // Before anyone runs: the lair's clock, but no bot's plan.
    let o = server.overlays();
    let bear = o
        .lairs
        .iter()
        .find(|l| l.key == (1, 2156))
        .unwrap_or_else(|| panic!("no clock for the cave bear: {o:?}"));
    assert_eq!(bear.respawn_secs, Some(120));
    let left = bear.ready_in_secs.expect("a time left");
    assert!((50..=61).contains(&left), "{left}");
    assert!(o.characters.is_empty());
    // A running bot's circuit and avoided rooms.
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
    let o = server.overlays();
    let ermias = o
        .characters
        .iter()
        .find(|c| c.name == "Ermias")
        .expect("Ermias's plan");
    assert_eq!(ermias.circuit, vec![(1, 2156)]);
    assert_eq!(ermias.camp, Some((1, 2150)));
    assert_eq!(ermias.avoid, vec![(1, 2142)]);
    // And over HTTP.
    let addr = web::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let (status, body) = get(addr, "/overlays").await;
    assert!(status.contains("200"), "{status}");
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["characters"][0]["name"], "Ermias");
    // The monster that stands in a room comes with the layout: the armour shop's keeper.
    let view = server.map((1, 2140), 2).unwrap();
    let shop = view.cells.iter().find(|c| c.cell.key == (1, 2142)).unwrap();
    assert_eq!(shop.boss.as_deref(), Some("Betram"));
    server.shutdown().await;
    sm.stop().await.unwrap();
}
