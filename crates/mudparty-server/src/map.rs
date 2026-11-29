//! The map (#69, design §14.10, §18.2): the rooms around one, laid out on the server from
//! the game data's exits (`mp_data::layout`), with what the page's tooltip and overlays
//! need from the game data and the compiled room files. Served as `GET /map`.

use std::collections::BTreeMap;
use std::sync::Arc;

use mp_data::GameData;
use mp_data::layout::{self, Cell, MapExit};
use mp_data::places::{Places, exit_kind_name};
use serde::Serialize;

/// How far out a layout goes when the page doesn't say.
pub const RADIUS: u32 = 12;
/// The most it goes: a whole realm is for later (design §18.6).
pub const MOST: u32 = 40;
/// Layouts kept, by origin and radius.
const KEPT: usize = 32;

/// A room on the map, with what the page shows of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MapCell {
    #[serde(flatten)]
    pub cell: Cell,
    /// From the game data, when it has the room.
    pub name: Option<String>,
    /// The shop's kind (`weapons`, `bank`, `training`), from the compiled room files.
    pub shop: Option<String>,
    /// A lair's respawn time as its file writes it.
    pub lair: Option<String>,
    /// The room's spell number, 0 for none.
    pub room_spell: i64,
    /// The boss that stands in it, from the compiled room files (#70).
    pub boss: Option<String>,
}

/// A lair's clock (#70): when it fills again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LairClock {
    pub key: (u32, u32),
    /// How long it takes to fill, when known.
    pub respawn_secs: Option<u64>,
    /// Seconds until it has filled (0: it has), when the respawn is known.
    pub ready_in_secs: Option<u64>,
}

/// What a running bot's routine has it do, for the map (#70).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub name: String,
    /// Its circuit's lairs, in order.
    pub circuit: Vec<(u32, u32)>,
    /// Its loop's waypoints, in order (#18).
    pub waypoints: Vec<(u32, u32)>,
    /// Where it camps.
    pub camp: Option<(u32, u32)>,
    /// Where it rests.
    pub rest: Option<(u32, u32)>,
    /// The rooms its walks keep out of.
    pub avoid: Vec<(u32, u32)>,
}

/// What the map draws over the layout, that changes as bots play (#70).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Overlays {
    pub lairs: Vec<LairClock>,
    pub characters: Vec<Plan>,
    /// The rooms the local places files say every walk keeps out of (#158).
    pub avoided: Vec<(u32, u32)>,
}

/// The map around one room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MapView {
    pub origin: (u32, u32),
    pub radius: u32,
    pub stubs: usize,
    pub cells: Vec<MapCell>,
}

/// Lays out the map around `from`.
pub fn build(gd: &GameData, places: &Places, from: (u32, u32), radius: u32) -> MapView {
    let l = layout::layout(from, radius, |(map, room)| {
        gd.exits(map.into(), room.into())
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.to_room > 0)
            .filter_map(|e| {
                Some(MapExit {
                    dir: e.dir,
                    to: (
                        u32::try_from(e.to_map).ok()?,
                        u32::try_from(e.to_room).ok()?,
                    ),
                    kind: exit_kind_name(e.exit_type),
                })
            })
            .collect()
    });
    let cells = l
        .cells
        .into_iter()
        .map(|cell| {
            let room = gd.room(cell.key.0.into(), cell.key.1.into()).ok().flatten();
            MapCell {
                name: room.as_ref().map(|r| r.name.clone()),
                room_spell: room.as_ref().map_or(0, |r| r.roomspell),
                shop: places.shop_kind(cell.key).map(str::to_owned),
                lair: places.lair_respawn(cell.key).map(str::to_owned),
                boss: places.facts(cell.key).and_then(|f| f.boss),
                cell,
            }
        })
        .collect();
    MapView {
        origin: l.origin,
        radius,
        stubs: l.stubs,
        cells,
    }
}

/// A room found by a search (#157).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoomHit {
    pub key: (u32, u32),
    pub name: String,
    /// The compiled area it's in, if any.
    pub area: Option<String>,
}

/// One exit, for the room details panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetailExit {
    pub dir: &'static str,
    pub to: (u32, u32),
    pub to_name: Option<String>,
    pub kind: String,
}

/// Everything the room details panel shows (#157).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoomDetails {
    pub key: (u32, u32),
    pub name: String,
    pub area: Option<String>,
    pub slug: Option<String>,
    pub exits: Vec<DetailExit>,
    pub shop: Option<mp_data::places::ShopFacts>,
    pub lair: Option<mp_data::places::LairFacts>,
    /// The room spell's name, when it has one.
    pub room_spell: Option<String>,
}

const DIRS: [&str; 10] = ["n", "s", "e", "w", "ne", "nw", "se", "sw", "u", "d"];

fn key_of(text: &str) -> Option<(u32, u32)> {
    let (m, r) = text.trim().split_once('/')?;
    Some((m.trim().parse().ok()?, r.trim().parse().ok()?))
}

/// Rooms matching `text`: a key (`1/2150`) finds its room, anything else rooms with it in
/// their names, map 1's first.
pub fn find(gd: &GameData, places: &Places, text: &str, limit: usize) -> Vec<RoomHit> {
    let area = |k: (u32, u32)| places.facts(k).map(|f| f.area);
    if let Some(k) = key_of(text) {
        return gd
            .room(k.0.into(), k.1.into())
            .ok()
            .flatten()
            .map(|r| RoomHit {
                key: k,
                name: r.name,
                area: area(k),
            })
            .into_iter()
            .collect();
    }
    if text.trim().is_empty() {
        return Vec::new();
    }
    gd.rooms_named(text, limit)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(m, r, name)| {
            let k = (u32::try_from(m).ok()?, u32::try_from(r).ok()?);
            Some(RoomHit {
                key: k,
                name,
                area: area(k),
            })
        })
        .collect()
}

/// A room's details: none for a room the game data hasn't.
pub fn details(gd: &GameData, places: &Places, key: (u32, u32)) -> Option<RoomDetails> {
    let room = gd.room(key.0.into(), key.1.into()).ok()??;
    let facts = places.facts(key);
    let exits = gd
        .exits(key.0.into(), key.1.into())
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.to_room > 0)
        .filter_map(|e| {
            let to = (
                u32::try_from(e.to_map).ok()?,
                u32::try_from(e.to_room).ok()?,
            );
            Some(DetailExit {
                dir: DIRS.get(usize::from(e.dir)).copied()?,
                to,
                to_name: gd.room(e.to_map, e.to_room).ok().flatten().map(|r| r.name),
                kind: exit_kind_name(e.exit_type),
            })
        })
        .collect();
    let room_spell = (room.roomspell > 0)
        .then(|| gd.spells().ok())
        .flatten()
        .and_then(|all| all.into_iter().find(|s| s.number == room.roomspell))
        .map(|s| s.name);
    Some(RoomDetails {
        key,
        name: room.name,
        area: facts.as_ref().map(|f| f.area.clone()),
        slug: facts.as_ref().map(|f| f.slug.clone()),
        exits,
        shop: facts.as_ref().and_then(|f| f.shop.clone()),
        lair: facts.and_then(|f| f.lair),
        room_spell,
    })
}

/// Layouts already made, by origin and radius, so a page following a walk doesn't lay out
/// the same rooms again each step.
#[derive(Debug, Default)]
pub struct MapCache(BTreeMap<MapKey, (u64, Arc<MapView>)>, u64);

/// A layout's origin and radius.
type MapKey = ((u32, u32), u32);

impl MapCache {
    pub fn get(&mut self, key: MapKey) -> Option<Arc<MapView>> {
        self.1 += 1;
        let now = self.1;
        let (used, view) = self.0.get_mut(&key)?;
        *used = now;
        Some(Arc::clone(view))
    }

    pub fn put(&mut self, key: MapKey, view: Arc<MapView>) {
        self.1 += 1;
        if self.0.len() >= KEPT
            && let Some(oldest) = self.0.iter().min_by_key(|(_, (u, _))| *u).map(|(k, _)| *k)
        {
            self.0.remove(&oldest);
        }
        self.0.insert(key, (self.1, view));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}
