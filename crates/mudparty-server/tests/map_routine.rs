//! Building a routine on the map (#71, design §14.10, §18): the rooms clicked as a loop's
//! waypoints, lairs for a circuit above it, and a room to rest in, saved as
//! `routines/<name>.yaml`; the file reads, and `check` finds nothing wrong with it.

use std::fs;
use std::path::Path;
use std::time::Duration;

use mp_config::{Amount, CharacterConfig, Place, RuleSpec, load_routine};
use mp_silvermere::StockSilvermere;
use mudparty_server::{BuiltRest, BuiltRoutine, BuiltWaypoint, Server, compile_places};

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
    compile_places(dir, Some("dungeon")).unwrap();
}

fn wp(key: (u32, u32)) -> BuiltWaypoint {
    BuiltWaypoint {
        key,
        command: None,
        delay: Duration::ZERO,
        no_rest: false,
    }
}

fn shops() -> BuiltRoutine {
    BuiltRoutine {
        name: "shops".into(),
        waypoints: vec![
            wp((1, 2140)),
            wp((1, 2141)),
            BuiltWaypoint {
                command: Some("look".into()),
                delay: Duration::from_secs(1),
                no_rest: true,
                ..wp((1, 2142))
            },
        ],
        lairs: Vec::new(),
        rest: None,
        overwrite: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_loop_built_on_the_map_is_saved_as_a_routine_that_reads() {
    let sm = StockSilvermere::start(&[], false).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    data_root(dir.path(), &sm);
    let server = Server::start(dir.path()).await.unwrap();

    let said = server.save_routine(&shops()).unwrap();
    assert!(said.contains("routines/shops.yaml"), "{said}");
    let file = dir.path().join("routines/shops.yaml");
    let text = fs::read_to_string(&file).unwrap();
    // It reads as a routine, its places written in full so they can't be ambiguous.
    let c = CharacterConfig::from_yaml("schema: 1\nname: Ermias\nroutine: shops\n").unwrap();
    let r = load_routine(
        &dir.path().join("routines"),
        "Ermias",
        c.routine.as_ref().unwrap(),
    )
    .unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(r.name, "shops");
    let RuleSpec::Loop(l) = &r.rules[0] else {
        panic!("{text}");
    };
    assert_eq!(
        l.waypoints[0].at,
        Place::Named("newhaven:village-entrance".into())
    );
    assert_eq!(l.waypoints[2].command.as_deref(), Some("look"));
    assert_eq!(l.waypoints[2].delay, Duration::from_secs(1));
    assert!(l.waypoints[2].no_rest);
    // `check` finds nothing wrong with it.
    let found = mudparty_server::check(dir.path(), &file, None).unwrap();
    assert!(found.problems.is_empty(), "{:?}\n{text}", found.problems);

    // Saving over it is refused, unless asked.
    let e = server.save_routine(&shops()).unwrap_err();
    assert!(e.contains("already"), "{e}");
    let mut again = shops();
    again.overwrite = true;
    again.waypoints.pop();
    server.save_routine(&again).unwrap();

    // Lairs make a circuit above the loop, and a rest room a rest rule above both.
    let hunt = BuiltRoutine {
        name: "bear-loop".into(),
        lairs: vec![(1, 2156)],
        rest: Some(BuiltRest {
            key: (1, 2146),
            hp_below: 50,
        }),
        ..shops()
    };
    server.save_routine(&hunt).unwrap();
    let c = CharacterConfig::from_yaml("schema: 1\nname: Ermias\nroutine: bear-loop\n").unwrap();
    let r = load_routine(
        &dir.path().join("routines"),
        "Ermias",
        c.routine.as_ref().unwrap(),
    )
    .unwrap();
    let RuleSpec::Rest(rest) = &r.rules[0] else {
        panic!("{:?}", r.rules);
    };
    assert_eq!(rest.when.hp_below, Some(Amount::Percent(50)));
    let RuleSpec::Circuit(circuit) = &r.rules[1] else {
        panic!("{:?}", r.rules);
    };
    assert_eq!(
        circuit.lairs,
        vec![Place::Named("dungeon:small-cavern-2156".into())]
    );
    assert!(matches!(r.rules[2], RuleSpec::Loop(_)));

    // A name that isn't a plain word, or no waypoints, is refused.
    let bad = BuiltRoutine {
        name: "my loop".into(),
        ..shops()
    };
    assert!(server.save_routine(&bad).is_err());
    let empty = BuiltRoutine {
        name: "empty".into(),
        waypoints: Vec::new(),
        ..shops()
    };
    assert!(server.save_routine(&empty).is_err());
    server.shutdown().await;
    sm.stop().await.unwrap();
}
