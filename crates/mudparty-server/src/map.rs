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
