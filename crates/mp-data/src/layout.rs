//! The map's layout (#69, design §14.10, §18.2), as MudPlay's `BfsMapper` lays out its
//! map: a breadth-first walk over the rooms' exits from one room, each room one cell over
//! from the room it was reached from, in the exit's direction.
//!
//! - North is up the screen, so `y` grows southward.
//! - Up and down are other levels, the same `x`/`y` a level above or below, and flags on the
//!   cell; the page draws other levels faintly.
//! - MajorMUD's geometry doesn't always close (north then south needn't come back). A room
//!   whose cell is already taken is left out of this layout, and its exit kept as a stub. An
//!   exit to a room already placed somewhere other than the next cell over is kept, marked
//!   `bent`, for the page to draw as a curve.
//! - The walk stops `radius` steps out; an exit past the edge is marked `beyond`.

use std::collections::{BTreeMap, VecDeque};

use serde::Serialize;

/// One exit of a room, as the layout is given it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapExit {
    /// 0..9: N S E W NE NW SE SW U D, as the game data numbers them.
    pub dir: u8,
    /// The room it leads to.
    pub to: (u32, u32),
    /// The exit's kind as the room files write it: `normal`, `door`, `gate`, ...
    pub kind: String,
}

/// One exit of a laid-out room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CellExit {
    /// `n`, `s`, `e`, `w`, `ne`, `nw`, `se`, `sw`, `u`, `d`.
    pub dir: &'static str,
    pub to: (u32, u32),
    pub kind: String,
    /// The room it leads to wouldn't fit, so it isn't on this layout.
    pub stub: bool,
    /// The room it leads to is on the layout, but not in the next cell over.
    pub bent: bool,
    /// The room it leads to is past the layout's edge.
    pub beyond: bool,
}

/// A room on the layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cell {
    pub key: (u32, u32),
    pub x: i32,
    pub y: i32,
    /// 0 for the origin's level; up is +1.
    pub level: i32,
    pub up: bool,
    pub down: bool,
    pub exits: Vec<CellExit>,
}

/// The rooms around one, placed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Layout {
    pub origin: (u32, u32),
    pub cells: Vec<Cell>,
    /// How many exits are stubs: a layout with many reads badly from this origin.
    pub stubs: usize,
}

const NAMES: [&str; 10] = ["n", "s", "e", "w", "ne", "nw", "se", "sw", "u", "d"];

/// Each direction's step: (dx, dy, dlevel).
fn step(dir: u8) -> Option<(i32, i32, i32)> {
    Some(match dir {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (1, 0, 0),
        3 => (-1, 0, 0),
        4 => (1, -1, 0),
        5 => (-1, -1, 0),
        6 => (1, 1, 0),
        7 => (-1, 1, 0),
        8 => (0, 0, 1),
        9 => (0, 0, -1),
        _ => return None,
    })
}

/// Lays out the rooms within `radius` steps of `origin`, reading each room's exits from
/// `exits`.
pub fn layout(
    origin: (u32, u32),
    radius: u32,
    exits: impl Fn((u32, u32)) -> Vec<MapExit>,
) -> Layout {
    // Where each room went, and which room has each cell.
    let mut placed: BTreeMap<(u32, u32), (i32, i32, i32)> = BTreeMap::new();
    let mut taken: BTreeMap<(i32, i32, i32), (u32, u32)> = BTreeMap::new();
    let mut depth: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    let mut order: Vec<(u32, u32)> = Vec::new();
    let mut read: BTreeMap<(u32, u32), Vec<MapExit>> = BTreeMap::new();
    placed.insert(origin, (0, 0, 0));
    taken.insert((0, 0, 0), origin);
    depth.insert(origin, 0);
    let mut queue = VecDeque::from([origin]);
    while let Some(room) = queue.pop_front() {
        order.push(room);
        let here = placed[&room];
        let d = depth[&room];
        let out = exits(room);
        if d < radius {
            for e in &out {
                let Some((dx, dy, dl)) = step(e.dir) else {
                    continue;
                };
                if placed.contains_key(&e.to) {
                    continue;
                }
                let cell = (here.0 + dx, here.1 + dy, here.2 + dl);
                if taken.contains_key(&cell) {
                    continue;
                }
                placed.insert(e.to, cell);
                taken.insert(cell, e.to);
                depth.insert(e.to, d + 1);
                queue.push_back(e.to);
            }
        }
        read.insert(room, out);
    }
    let mut stubs = 0;
    let cells = order
        .iter()
        .map(|room| {
            let (x, y, level) = placed[room];
            let out = &read[room];
            let edge = depth[room] >= radius;
            let exits = out
                .iter()
                .filter_map(|e| {
                    let (dx, dy, dl) = step(e.dir)?;
                    let next = (x + dx, y + dy, level + dl);
                    let (stub, bent, beyond) = match placed.get(&e.to) {
                        Some(at) => (false, *at != next, false),
                        // Unplaced past the edge: off the map, not a misfit.
                        None if edge => (false, false, true),
                        None => (true, false, false),
                    };
                    stubs += usize::from(stub);
                    Some(CellExit {
                        dir: NAMES[usize::from(e.dir)],
                        to: e.to,
                        kind: e.kind.clone(),
                        stub,
                        bent,
                        beyond,
                    })
                })
                .collect();
            Cell {
                key: *room,
                x,
                y,
                level,
                up: out.iter().any(|e| e.dir == 8),
                down: out.iter().any(|e| e.dir == 9),
                exits,
            }
        })
        .collect();
    Layout {
        origin,
        cells,
        stubs,
    }
}
