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

const MapLogic = {
  CELL, MIN_ZOOM, MAX_ZOOM, DELTA, project, unproject, zoomAbout, panBy, centerOn, keyText,
  byKey, exitEnd, onLevel, needsLayout, tooltip, detailRows, isClick,
};
if (typeof module !== "undefined") module.exports = MapLogic;
