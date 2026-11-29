// The map's logic (#69): projecting the layout's cells onto the screen, zooming about the
// cursor, where each exit's line ends, and when the page asks the server for a new layout.
// Run by `node --test`, from tests/page.rs.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const M = require("../../static/map.js");

const view = () => ({ cx: 0, cy: 0, zoom: 1, w: 400, h: 300 });

// The village entrance and its neighbours, as `GET /map` gives them.
const map = {
  origin: [1, 2140],
  radius: 4,
  stubs: 0,
  cells: [
    { key: [1, 2140], x: 0, y: 0, level: 0, up: false, down: false, name: "Village Entrance",
      exits: [
        { dir: "n", to: [1, 2141], kind: "normal", stub: false, bent: false, beyond: false },
        { dir: "s", to: [1, 2142], kind: "normal", stub: false, bent: false, beyond: false },
        { dir: "w", to: [1, 9], kind: "door", stub: true, bent: false, beyond: false },
        { dir: "se", to: [1, 7], kind: "normal", stub: false, bent: true, beyond: false },
      ] },
    { key: [1, 2141], x: 0, y: -1, level: 0, up: true, down: false, name: "Weapons Shop", exits: [] },
    { key: [1, 2142], x: 0, y: 1, level: 0, up: false, down: false, name: "Armour Shop", exits: [] },
    { key: [1, 7], x: 3, y: 2, level: 0, up: false, down: false, name: "Far", exits: [] },
    { key: [1, 8], x: 0, y: -1, level: 1, up: false, down: true, name: "Loft", exits: [] },
  ],
};

test("a cell projects to the middle of the screen at the view's centre", () => {
  assert.deepEqual(M.project(0, 0, view()), [200, 150]);
  // One cell north is one cell's width up the screen.
  assert.deepEqual(M.project(0, -1, view()), [200, 150 - M.CELL]);
  // Zoomed in, cells are further apart.
  const v = { ...view(), zoom: 2 };
  assert.deepEqual(M.project(1, 0, v), [200 + 2 * M.CELL, 150]);
});

test("unproject undoes project", () => {
  const v = { cx: 37, cy: -12, zoom: 1.7, w: 640, h: 480 };
  const [sx, sy] = M.project(2, -3, v);
  const [x, y] = M.unproject(sx, sy, v);
  assert.ok(Math.abs(x - 2) < 1e-9 && Math.abs(y + 3) < 1e-9);
});

test("zooming keeps the point under the cursor still, and stays in bounds", () => {
  const v = view();
  const before = M.unproject(300, 100, v);
  const z = M.zoomAbout(v, 300, 100, 1.5);
  assert.equal(z.zoom, 1.5);
  const after = M.unproject(300, 100, z);
  assert.ok(Math.abs(before[0] - after[0]) < 1e-9 && Math.abs(before[1] - after[1]) < 1e-9);
  assert.equal(M.zoomAbout(v, 0, 0, 100).zoom, M.MAX_ZOOM);
  assert.equal(M.zoomAbout(v, 0, 0, 0.001).zoom, M.MIN_ZOOM);
});

test("a drag pans the view by the screen distance", () => {
  const p = M.panBy({ ...view(), zoom: 2 }, 40, -20);
  // The world moves with the pointer: the centre goes the other way, at the zoom's scale.
  assert.equal(p.cx, -20);
  assert.equal(p.cy, 10);
});

test("an exit to the next cell ends there; a stub stops short; a bent one goes to its room", () => {
  const by = M.byKey(map);
  const entrance = by.get("1/2140");
  const end = (dir) => M.exitEnd(entrance, entrance.exits.find((e) => e.dir === dir), by);
  assert.deepEqual(end("n"), { x: 0, y: -1, short: false });
  const w = end("w");
  assert.ok(w.short);
  assert.ok(w.x < 0 && w.x > -1 && w.y === 0, JSON.stringify(w));
  // A bent exit's line goes to the room where it was placed, drawn as a curve.
  assert.deepEqual(end("se"), { x: 3, y: 2, short: false, bent: true });
});

test("only the level shown is drawn solid; the others are faint", () => {
  const solid = M.onLevel(map, 0).map((c) => c.key[1]);
  assert.deepEqual(solid, [2140, 2141, 2142, 7]);
  assert.deepEqual(M.onLevel(map, 1).map((c) => c.key[1]), [8]);
});

test("a new layout is asked for when a character nears the edge, or leaves it", () => {
  assert.equal(M.needsLayout(map, [1, 2140]), false, "the origin");
  assert.equal(M.needsLayout(map, [1, 2141]), false, "one step out of four");
  assert.equal(M.needsLayout(map, [1, 7]), true, "three steps out: near the edge");
  assert.equal(M.needsLayout(map, [1, 99]), true, "off the layout");
  assert.equal(M.needsLayout(null, [1, 2140]), true, "no layout yet");
});

test("a room's tooltip names it, its key, its exits and its shop or lair", () => {
  const t = M.tooltip({ ...map.cells[0], shop: "specific", lair: "2m" });
  assert.match(t, /Village Entrance/);
  assert.match(t, /1\/2140/);
  assert.match(t, /exits: n, s, w \(door\), se/);
  assert.match(t, /shop: specific/);
  assert.match(t, /lair: respawns 2m/);
});

// The room details panel (#157), from `GET /room`.
const details = {
  key: [1, 2141], name: "Newhaven, Weapons Shop", area: "newhaven", slug: "weapons-shop",
  exits: [{ dir: "s", to: [1, 2140], to_name: "Newhaven, Village Entrance", kind: "normal" },
          { dir: "u", to: [1, 9], to_name: null, kind: "door" }],
  shop: { name: "Newhaven Arms", kind: "specific", sells: ["quarterstaff", "club"], trains: null },
  lair: null, room_spell: null,
};

test("the details panel names the room, its exits and what its shop sells", () => {
  const rows = M.detailRows(details);
  const row = (label) => rows.find((r) => r.label === label);
  assert.equal(row("room").text, "Newhaven, Weapons Shop");
  assert.equal(row("key").text, "1/2141 · newhaven:weapons-shop");
  assert.deepEqual(row("exits").items, ["south: Newhaven, Village Entrance (1/2140)", "up: 1/9 (door)"]);
  assert.equal(row("shop").text, "Newhaven Arms (specific): quarterstaff, club");
  assert.equal(row("lair"), undefined, "no lair, no row");
});

test("a lair's row names its monsters and respawn", () => {
  const rows = M.detailRows({ ...details, shop: null, lair: { monsters: ["cave bear"], respawn: "4m" } });
  assert.equal(rows.find((r) => r.label === "lair").text, "cave bear · respawns 4m");
});

test("a press that barely moves is a click, not a drag", () => {
  assert.equal(M.isClick({ x: 10, y: 10 }, { x: 12, y: 11 }), true);
  assert.equal(M.isClick({ x: 10, y: 10 }, { x: 30, y: 10 }), false);
});

// The overlays (#70), from `GET /overlays`.
test("a lair's timer reads as minutes and seconds, or ready", () => {
  assert.equal(M.timerText(0), "ready");
  assert.equal(M.timerText(65), "1:05");
  assert.equal(M.timerText(9), "0:09");
  assert.equal(M.timerText(3600), "60:00");
  assert.equal(M.timerText(null), null, "no respawn known, no timer");
});

test("each room's marks come from the overlays", () => {
  const overlays = {
    lairs: [{ key: [1, 2156], respawn_secs: 120, ready_in_secs: 42 }],
    characters: [
      { name: "Ermias", circuit: [[1, 2156], [1, 2152]], camp: [1, 2150], rest: [1, 2146], avoid: [[1, 2142]] },
      { name: "Kaelen", circuit: [[1, 2156]], camp: null, rest: null, avoid: [] },
    ],
  };
  const marks = M.marks(overlays, ["Ermias", "Kaelen"]);
  assert.equal(marks.get("1/2156").ready_in, 42);
  assert.deepEqual(marks.get("1/2156").circuit, [{ who: 0, n: 1 }, { who: 1, n: 1 }]);
  assert.deepEqual(marks.get("1/2152").circuit, [{ who: 0, n: 2 }]);
  assert.deepEqual(marks.get("1/2150").camp, [0]);
  assert.deepEqual(marks.get("1/2146").rest, [0]);
  assert.equal(marks.get("1/2142").avoid, true);
  assert.equal(marks.get("1/1"), undefined);
});

test("every overlay has a legend line and is on by default", () => {
  for (const o of M.OVERLAYS) {
    assert.ok(o.id && o.label && o.legend, JSON.stringify(o));
    assert.equal(o.on, true);
  }
  for (const id of ["shops", "trainers", "banks", "lairs", "keepers", "avoided", "circuits", "gates", "teleports"]) {
    assert.ok(M.OVERLAYS.some((o) => o.id === id), id);
  }
});

test("the tooltip says who stands in a room", () => {
  assert.match(M.tooltip({ key: [1, 2142], name: "Armour Shop", exits: [], boss: "Betram" }), /stands here: Betram/);
});

// The right-click menu (#158).
test("the room menu offers walking only with someone to walk", () => {
  const cell = { key: [1, 2141], name: "Weapons Shop", exits: [] };
  const ids = (ctx) => M.menuItems(cell, ctx).map((i) => i.id);
  assert.deepEqual(ids({ follow: "Ermias", avoided: false }),
    ["walk", "run", "destination", "center", "save", "avoid", "details"]);
  assert.deepEqual(ids({ follow: null, avoided: false }), ["center", "save", "avoid", "details"]);
  const avoid = M.menuItems(cell, { follow: "Ermias", avoided: true }).find((i) => i.id === "avoid");
  assert.equal(avoid.label, "Stop avoiding this room");
  assert.match(M.menuItems(cell, { follow: "Ermias" }).find((i) => i.id === "walk").label, /Ermias/);
});

test("recent destinations keep the last few, newest first, once each", () => {
  let r = [];
  for (const k of [[1, 1], [1, 2], [1, 1], [1, 3]]) r = M.remember(r, k, 3);
  assert.deepEqual(r, [[1, 3], [1, 1], [1, 2]]);
  r = M.remember(r, [1, 4], 3);
  assert.deepEqual(r, [[1, 4], [1, 3], [1, 1]]);
});

// Building a routine on the map (#71).
test("waypoints are added in order, moved and taken off", () => {
  let b = M.newBuild();
  b = M.addWaypoint(b, [1, 1]);
  b = M.addWaypoint(b, [1, 2]);
  b = M.addWaypoint(b, [1, 3]);
  assert.deepEqual(b.waypoints.map((w) => w.key[1]), [1, 2, 3]);
  b = M.moveWaypoint(b, 2, -1);
  assert.deepEqual(b.waypoints.map((w) => w.key[1]), [1, 3, 2]);
  b = M.moveWaypoint(b, 0, -1);
  assert.deepEqual(b.waypoints.map((w) => w.key[1]), [1, 3, 2], "the first can't go up");
  b = M.dropWaypoint(b, 1);
  assert.deepEqual(b.waypoints.map((w) => w.key[1]), [1, 2]);
});

test("the legs to preview go round to the first again", () => {
  let b = M.newBuild();
  assert.deepEqual(M.legs(b), []);
  b = M.addWaypoint(b, [1, 1]);
  assert.deepEqual(M.legs(b), [], "one waypoint: no walk");
  b = M.addWaypoint(b, [1, 2]);
  b = M.addWaypoint(b, [1, 3]);
  assert.deepEqual(M.legs(b), [[[1, 1], [1, 2]], [[1, 2], [1, 3]], [[1, 3], [1, 1]]]);
});

test("a lair goes in the circuit once, and the body says what to save", () => {
  let b = M.newBuild();
  b = M.addWaypoint(b, [1, 1]);
  b.waypoints[0].command = "search";
  b.waypoints[0].delay = 2;
  b = M.toggleLair(b, [1, 9]);
  b = M.toggleLair(b, [1, 9]);
  assert.deepEqual(b.lairs, [], "twice: off again");
  b = M.toggleLair(b, [1, 9]);
  b.rest = { key: [1, 5], hp_below: 50 };
  b.name = "my-loop";
  assert.deepEqual(M.buildBody(b, false), {
    name: "my-loop",
    waypoints: [{ key: [1, 1], command: "search", delay: 2, no_rest: false }],
    lairs: [[1, 9]],
    rest: { key: [1, 5], hp_below: 50 },
    overwrite: false,
  });
});
