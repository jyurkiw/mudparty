//! The map's layout (#69, design §14.10, §18.2): rooms placed on a grid by a breadth-first
//! walk over their exits from one room, as MudPlay's `BfsMapper` does. Up and down go to
//! the level above or below; a room the geometry won't fit is left out and its exit drawn
//! as a stub.

use std::collections::BTreeMap;

use mp_data::layout::{Cell, Layout, MapExit, layout};

/// Directions as the game data numbers them: N S E W NE NW SE SW U D.
const N: u8 = 0;
const S: u8 = 1;
const E: u8 = 2;
const W: u8 = 3;
const NE: u8 = 4;
const U: u8 = 8;
const D: u8 = 9;

/// A world of rooms on map 1: each `(room, [(dir, to)])`.
fn world(rooms: &[(u32, &[(u8, u32)])]) -> BTreeMap<(u32, u32), Vec<MapExit>> {
    rooms
        .iter()
        .map(|(r, exits)| {
            (
                (1, *r),
                exits
                    .iter()
                    .map(|(dir, to)| MapExit {
                        dir: *dir,
                        to: (1, *to),
                        kind: "normal".into(),
                    })
                    .collect(),
            )
        })
        .collect()
}

fn run(w: &BTreeMap<(u32, u32), Vec<MapExit>>, from: u32, radius: u32) -> Layout {
    layout((1, from), radius, |k| {
        w.get(&k).cloned().unwrap_or_default()
    })
}

fn cell(l: &Layout, room: u32) -> &Cell {
    l.cells
        .iter()
        .find(|c| c.key == (1, room))
        .unwrap_or_else(|| panic!("room {room} not laid out: {l:?}"))
}

fn at(l: &Layout, room: u32) -> (i32, i32, i32) {
    let c = cell(l, room);
    (c.x, c.y, c.level)
}

#[test]
fn rooms_go_one_cell_over_in_each_compass_direction() {
    // 1 in the middle; 2 north, 3 south, 4 east, 5 west, 6 north-east.
    let w = world(&[
        (1, &[(N, 2), (S, 3), (E, 4), (W, 5), (NE, 6)]),
        (2, &[(S, 1)]),
        (3, &[(N, 1)]),
        (4, &[(W, 1)]),
        (5, &[(E, 1)]),
        (6, &[]),
    ]);
    let l = run(&w, 1, 5);
    assert_eq!(l.origin, (1, 1));
    assert_eq!(at(&l, 1), (0, 0, 0));
    // y grows southward, as a screen does.
    assert_eq!(at(&l, 2), (0, -1, 0));
    assert_eq!(at(&l, 3), (0, 1, 0));
    assert_eq!(at(&l, 4), (1, 0, 0));
    assert_eq!(at(&l, 5), (-1, 0, 0));
    assert_eq!(at(&l, 6), (1, -1, 0));
    assert_eq!(l.stubs, 0);
}

#[test]
fn up_and_down_are_other_levels_and_marked_on_the_cell() {
    let w = world(&[(1, &[(U, 2), (D, 3)]), (2, &[(D, 1)]), (3, &[(U, 1)])]);
    let l = run(&w, 1, 5);
    assert_eq!(at(&l, 2), (0, 0, 1));
    assert_eq!(at(&l, 3), (0, 0, -1));
    let c = cell(&l, 1);
    assert!(c.up && c.down);
    assert!(cell(&l, 2).down && !cell(&l, 2).up);
}

#[test]
fn a_room_that_won_t_fit_is_a_stub() {
    // 1 east to 2, and 1 north to 3, whose east goes to 4: 4 would sit north of 2. Then 2's
    // north goes to 5, which wants the cell 4 already has.
    let w = world(&[
        (1, &[(E, 2), (N, 3)]),
        (2, &[(W, 1), (N, 5)]),
        (3, &[(S, 1), (E, 4)]),
        (4, &[(W, 3)]),
        (5, &[(S, 2)]),
    ]);
    let l = run(&w, 1, 5);
    // Breadth first: 2 and 3, then 2's north (5) before 3's east (4).
    assert_eq!(at(&l, 5), (1, -1, 0));
    assert!(l.cells.iter().all(|c| c.key != (1, 4)), "4 left out");
    let stub = cell(&l, 3).exits.iter().find(|e| e.to == (1, 4)).unwrap();
    assert!(stub.stub);
    assert_eq!(l.stubs, 1);
}

#[test]
fn an_exit_to_a_room_already_placed_elsewhere_is_bent() {
    // A loop that doesn't close: 1 east 2, 2 north 3, 3 west 4, 4 south... to 2, not 1.
    let w = world(&[
        (1, &[(E, 2), (N, 4)]),
        (2, &[(W, 1), (N, 3)]),
        (3, &[(S, 2), (W, 4)]),
        (4, &[(S, 2), (E, 3)]),
    ]);
    let l = run(&w, 1, 5);
    let e = cell(&l, 4).exits.iter().find(|e| e.dir == "s").unwrap();
    assert_eq!(e.to, (1, 2));
    assert!(
        e.bent,
        "4's south goes to 2, which isn't the cell south of it"
    );
    assert!(!e.stub);
}

#[test]
fn the_walk_stops_at_the_radius() {
    // A line of rooms going east: 1 2 3 4 5.
    let w = world(&[
        (1, &[(E, 2)]),
        (2, &[(W, 1), (E, 3)]),
        (3, &[(W, 2), (E, 4)]),
        (4, &[(W, 3), (E, 5)]),
        (5, &[(W, 4)]),
    ]);
    let l = run(&w, 1, 2);
    let keys: Vec<u32> = l.cells.iter().map(|c| c.key.1).collect();
    assert_eq!(keys.len(), 3, "{keys:?}");
    // The last room's onward exit leads off the map, and says so.
    let e = cell(&l, 3).exits.iter().find(|e| e.dir == "e").unwrap();
    assert!(e.beyond && !e.stub);
}

#[test]
fn exits_are_named_and_keep_their_kind() {
    let mut w = world(&[(1, &[(N, 2)]), (2, &[])]);
    w.get_mut(&(1, 1)).unwrap()[0].kind = "door".into();
    let l = run(&w, 1, 3);
    let e = &cell(&l, 1).exits[0];
    assert_eq!(e.dir, "n");
    assert_eq!(e.kind, "door");
}
