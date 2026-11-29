// The map's logic (#69, design §18): where the server's layout (`GET /map`) goes on the
// screen, zooming about the cursor, panning, where each exit's line ends, and when to ask
// for a new layout. The page draws; this reckons. Apart from the page so Node can test it.
"use strict";

// A cell's size in screen pixels at zoom 1, and how far the zoom goes either way.
const CELL = 36;
const MIN_ZOOM = 0.15;
const MAX_ZOOM = 4;

// Each direction's step on the grid; north is up the screen.
const DELTA = {
  n: [0, -1], s: [0, 1], e: [1, 0], w: [-1, 0],
  ne: [1, -1], nw: [-1, -1], se: [1, 1], sw: [-1, 1],
};

// The view: the world point at the centre (`cx`, `cy`, in pixels at zoom 1), the zoom, and
// the screen's size.
function project(x, y, v) {
  return [(x * CELL - v.cx) * v.zoom + v.w / 2, (y * CELL - v.cy) * v.zoom + v.h / 2];
}

// The grid point under a screen point.
function unproject(sx, sy, v) {
  return [((sx - v.w / 2) / v.zoom + v.cx) / CELL, ((sy - v.h / 2) / v.zoom + v.cy) / CELL];
}

// Zoom by `factor` about the screen point (`sx`, `sy`): the world point under it stays put.
function zoomAbout(v, sx, sy, factor) {
  const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.zoom * factor));
  // The world point under the cursor, in zoom-1 pixels.
  const wx = (sx - v.w / 2) / v.zoom + v.cx;
  const wy = (sy - v.h / 2) / v.zoom + v.cy;
  return { ...v, zoom, cx: wx - (sx - v.w / 2) / zoom, cy: wy - (sy - v.h / 2) / zoom };
}

// A drag of (`dx`, `dy`) screen pixels: the world moves with the pointer.
function panBy(v, dx, dy) {
  return { ...v, cx: v.cx - dx / v.zoom, cy: v.cy - dy / v.zoom };
}

// The view centred on a cell.
function centerOn(v, cell) {
  return { ...v, cx: cell.x * CELL, cy: cell.y * CELL };
}

const keyText = (k) => `${k[0]}/${k[1]}`;

// The layout's cells by `map/room`.
function byKey(map) {
  return new Map(map.cells.map((c) => [keyText(c.key), c]));
}

// Where an exit's line ends, in grid units: the next cell over; for a bent exit, the room
// where it was placed (`bent`, to draw as a curve); for a stub, or one past the edge, a short
// way out in its direction (`short`). Up and down have no line: they're glyphs on the cell.
function exitEnd(cell, exit, by) {
  const d = DELTA[exit.dir];
  if (!d) return null;
  if (exit.stub || exit.beyond || !by.has(keyText(exit.to))) {
    return { x: cell.x + d[0] * 0.4, y: cell.y + d[1] * 0.4, short: true };
  }
  const to = by.get(keyText(exit.to));
  if (exit.bent || to.level !== cell.level) return { x: to.x, y: to.y, short: false, bent: true };
  return { x: to.x, y: to.y, short: false };
}

// The cells on one level, in the layout's order.
function onLevel(map, level) {
  return map.cells.filter((c) => c.level === level);
}

// Whether to ask the server for a layout around `key`: there's none, the room isn't on it,
// or it's within two steps of the edge, so the next steps would walk off the drawn area.
function needsLayout(map, key) {
  if (!map) return true;
  const c = byKey(map).get(keyText(key));
  if (!c) return true;
  const origin = byKey(map).get(keyText(map.origin));
  const out = Math.max(Math.abs(c.x - origin.x), Math.abs(c.y - origin.y), Math.abs(c.level - origin.level));
  return out >= map.radius - 1;
}

// A room's tooltip: its name, key, exits, and its shop, lair and room spell.
function tooltip(c) {
  const exits = c.exits.map((e) => (e.kind && e.kind !== "normal" ? `${e.dir} (${e.kind})` : e.dir));
  const lines = [c.name || "(unnamed room)", keyText(c.key), `exits: ${exits.join(", ") || "none"}`];
  if (c.shop) lines.push(`shop: ${c.shop}`);
  if (c.lair) lines.push(`lair: respawns ${c.lair}`);
  if (c.boss) lines.push(`stands here: ${c.boss}`);
  if (c.room_spell) lines.push(`room spell: #${c.room_spell}`);
  return lines.join("\n");
}

const DIR_WORDS = {
  n: "north", s: "south", e: "east", w: "west", ne: "northeast", nw: "northwest",
  se: "southeast", sw: "southwest", u: "up", d: "down",
};

// The room details panel's rows (#157), from `GET /room`: each a label and its text, or its
// items for a list. A part the room hasn't (a shop, a lair) has no row.
function detailRows(d) {
  const rows = [{ label: "room", text: d.name }];
  rows.push({ label: "key", text: keyText(d.key) + (d.area ? ` · ${d.area}:${d.slug}` : "") });
  rows.push({ label: "exits", items: d.exits.map((e) => {
    const where = e.to_name ? `${e.to_name} (${keyText(e.to)})` : keyText(e.to);
    return `${DIR_WORDS[e.dir] || e.dir}: ${where}` + (e.kind && e.kind !== "normal" ? ` (${e.kind})` : "");
  }) });
  if (d.shop) {
    const sells = d.shop.sells.length ? `: ${d.shop.sells.join(", ")}` : "";
    const trains = d.shop.trains ? ` · trains ${d.shop.trains}` : "";
    rows.push({ label: "shop", text: `${d.shop.name || "shop"} (${d.shop.kind})${sells}${trains}` });
  }
  if (d.lair) rows.push({ label: "lair", text: `${d.lair.monsters.join(", ")} · respawns ${d.lair.respawn}` });
  if (d.room_spell) rows.push({ label: "room spell", text: d.room_spell });
  return rows;
}

// Whether a press from `a` to `b` (screen points) was a click: it barely moved.
function isClick(a, b) {
  return Math.abs(a.x - b.x) + Math.abs(a.y - b.y) <= 4;
}

// The overlays (#70): each can be turned off, and each has a legend line.
const OVERLAYS = [
  { id: "shops", label: "Shops", legend: "blue: a shop", on: true },
  { id: "banks", label: "Banks", legend: "gold: a bank", on: true },
  { id: "trainers", label: "Trainers", legend: "purple: a trainer", on: true },
  { id: "lairs", label: "Lairs and timers", legend: "red edge: a lair, with the time until it fills again", on: true },
  { id: "keepers", label: "Who stands there", legend: "white corner: a named monster stands here (a shopkeeper, a guard, a boss)", on: true },
  { id: "avoided", label: "Avoided rooms", legend: "red cross: a running bot's walks keep out", on: true },
  { id: "circuits", label: "Circuits, camps and rests", legend: "numbers: a bot's circuit in order; c: where it camps; z: where it rests", on: true },
  { id: "gates", label: "Level gates", legend: "orange exit: only some levels may pass", on: true },
  { id: "teleports", label: "Teleports and map changes", legend: "violet exit: to another map", on: true },
];

// A lair's time left: `ready`, or minutes and seconds; none when its respawn isn't known.
function timerText(secs) {
  if (secs == null) return null;
  if (secs <= 0) return "ready";
  return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
}

// Each room's marks from `GET /overlays`, by `map/room`: `ready_in` for a lair's clock,
// `circuit` ({ who, n }: the character's index in `names`, and the lair's place in its
// circuit), `camp` and `rest` (characters' indexes), `avoid`.
function marks(overlays, names) {
  const out = new Map();
  const at = (k) => {
    const t = keyText(k);
    if (!out.has(t)) out.set(t, { circuit: [], camp: [], rest: [], avoid: false });
    return out.get(t);
  };
  for (const l of overlays.lairs || []) at(l.key).ready_in = l.ready_in_secs;
  // The local files' avoided rooms (#158), for every walk.
  for (const k of overlays.avoided || []) at(k).avoid = true;
  for (const p of overlays.characters || []) {
    const who = names.indexOf(p.name);
    if (who < 0) continue;
    p.circuit.forEach((k, i) => at(k).circuit.push({ who, n: i + 1 }));
    // A loop's waypoints (#18), lettered so they don't read as a circuit's lairs.
    (p.waypoints || []).forEach((k, i) => at(k).circuit.push({ who, n: `w${i + 1}` }));
    if (p.camp) at(p.camp).camp.push(who);
    if (p.rest) at(p.rest).rest.push(who);
    for (const k of p.avoid) at(k).avoid = true;
  }
  return out;
}

// The right-click menu on a room (#158): walking only with a character to walk.
function menuItems(cell, ctx) {
  const items = [];
  if (ctx.follow) {
    items.push({ id: "walk", label: `Walk ${ctx.follow} here` });
    items.push({ id: "run", label: `Run ${ctx.follow} here (combat off)` });
    items.push({ id: "destination", label: "Set as destination" });
  }
  items.push({ id: "center", label: "Center on this room" });
  items.push({ id: "save", label: "Save as Go To…" });
  items.push({ id: "avoid", label: ctx.avoided ? "Stop avoiding this room" : "Avoid this room" });
  items.push({ id: "details", label: "Details" });
  return items;
}

// Recent destinations: `key` first, once, at most `most` kept.
function remember(list, key, most) {
  const t = keyText(key);
  return [key, ...list.filter((k) => keyText(k) !== t)].slice(0, most);
}

// Building a routine on the map (#71): a loop's waypoints, a circuit's lairs, a rest.
function newBuild() {
  return { name: "", waypoints: [], lairs: [], rest: null };
}

function addWaypoint(b, key) {
  return { ...b, waypoints: [...b.waypoints, { key, command: "", delay: 0, no_rest: false }] };
}

// Waypoint `i` moved by `by` (-1 up, 1 down), staying in the list.
function moveWaypoint(b, i, by) {
  const j = i + by;
  if (j < 0 || j >= b.waypoints.length) return b;
  const w = [...b.waypoints];
  [w[i], w[j]] = [w[j], w[i]];
  return { ...b, waypoints: w };
}

function dropWaypoint(b, i) {
  return { ...b, waypoints: b.waypoints.filter((_, k) => k !== i) };
}

// A lair in the circuit, or out of it if it was.
function toggleLair(b, key) {
  const t = keyText(key);
  const on = b.lairs.some((k) => keyText(k) === t);
  return { ...b, lairs: on ? b.lairs.filter((k) => keyText(k) !== t) : [...b.lairs, key] };
}

// The walks a loop makes, waypoint to waypoint and round to the first again.
function legs(b) {
  const w = b.waypoints.map((x) => x.key);
  if (w.length < 2) return [];
  return w.map((k, i) => [k, w[(i + 1) % w.length]]);
}

// What `POST /routine` is sent.
function buildBody(b, overwrite) {
  return {
    name: b.name,
    waypoints: b.waypoints.map((w) => ({ key: w.key, command: w.command || null, delay: Number(w.delay) || 0,
                                         no_rest: !!w.no_rest })),
    lairs: b.lairs,
    rest: b.rest,
    overwrite,
  };
}

const MapLogic = {
  CELL, MIN_ZOOM, MAX_ZOOM, DELTA, project, unproject, zoomAbout, panBy, centerOn, keyText,
  byKey, exitEnd, onLevel, needsLayout, tooltip, detailRows, isClick, OVERLAYS, timerText, marks, menuItems, remember, newBuild, addWaypoint, moveWaypoint, dropWaypoint, toggleLair, legs,
  buildBody,
};
if (typeof module !== "undefined") module.exports = MapLogic;
