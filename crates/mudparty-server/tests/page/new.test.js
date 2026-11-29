// New character (#113, design §16.5): a name, a class, the account and its password make a
// new file, saved with no revision; then the editor opens it on its tabs. Characters in
// silvermere's database with no file yet are offered. Run by `node --test`.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { EditorSession, newConfig, nameProblem } = require("../../static/editor.js");

function fixture() {
  const sent = [];
  const s = new EditorSession({ send: (m) => sent.push(m), later: () => () => {}, changed: () => {} });
  return { s, sent };
}

const CHOICES = {
  v: 1, type: "choices", name: "", classes: [{ name: "Warrior", magery: 0, magelvl: 0 }, { name: "Mage", magery: 1, magelvl: 3 }],
  spells: [], monsters: [], items: [], routines: [], characters: ["Braven"],
  unfiled: [{ name: "Tzarst", class: "Mage" }],
};

test("New character asks for the choices, with the unfiled characters", () => {
  const { s, sent } = fixture();
  s.startNew();
  assert.equal(s.state().status, "new");
  assert.deepEqual(sent, [{ v: 1, type: "edit_choices", name: "" }]);
  s.onMessage(CHOICES);
  assert.deepEqual(s.state().choices.unfiled, [{ name: "Tzarst", class: "Mage" }]);
});

test("a new file is the name, the class and a login for the account", () => {
  assert.deepEqual(newConfig({ name: "Tzarst", class: "Mage", account: "tz" }), {
    schema: 1, name: "Tzarst", class: "Mage",
    login: { account: "tz", steps: "default-silvermere", takeover: true },
  });
  // The account defaults to the name; no class, none written.
  assert.deepEqual(newConfig({ name: "Kade", class: "", account: "" }), {
    schema: 1, name: "Kade", login: { account: "Kade", steps: "default-silvermere", takeover: true },
  });
});

test("a name is letters only, as the game's first names are, and new", () => {
  assert.equal(nameProblem("Tzarst", []), null);
  assert.match(nameProblem("", []), /name/);
  assert.match(nameProblem("Tz arst", []), /letters/);
  assert.match(nameProblem("../x", []), /letters/);
  assert.match(nameProblem("braven", ["Braven"]), /already/);
});

test("creating saves a new file, with no revision, and its password", () => {
  const { s, sent } = fixture();
  s.startNew();
  s.onMessage(CHOICES);
  sent.length = 0;
  s.create({ name: "Tzarst", class: "Mage", account: "Tzarst", password: "tz1" });
  assert.equal(s.state().status, "creating");
  const save = sent.at(-1);
  assert.equal(save.type, "edit_save");
  assert.equal(save.name, "Tzarst");
  assert.equal("rev" in save, false, "a new file has no revision");
  assert.equal(save.password, "tz1");
  assert.equal(save.config.class, "Mage");
});

test("once saved, the editor opens the new file on its tabs", () => {
  const { s, sent } = fixture();
  s.startNew();
  s.create({ name: "Tzarst", class: "Mage", account: "Tzarst", password: "tz1" });
  sent.length = 0;
  s.onMessage({ v: 1, type: "edit_saved", name: "Tzarst", rev: "r1" });
  assert.deepEqual(sent.map((m) => m.type), ["edit_open", "edit_choices"]);
  assert.equal(s.state().status, "opening");
  assert.equal(s.state().name, "Tzarst");
});

test("a refused new file says why, and the form stays", () => {
  const { s } = fixture();
  s.startNew();
  s.create({ name: "Braven", class: "", account: "Braven", password: "" });
  s.onMessage({ v: 1, type: "result", name: "Braven", ok: false, order: "edit_save", message: "Braven already has a file" });
  assert.equal(s.state().status, "new");
  assert.equal(s.state().error, "Braven already has a file");
  // A check's refusal too.
  s.create({ name: "Grond", class: "Nope", account: "Grond", password: "" });
  s.onMessage({ v: 1, type: "edit_checked", name: "Grond", yaml: "", config: null,
                problems: ["characters/Grond.yaml: class: no class \"Nope\""], findings: [] });
  assert.equal(s.state().status, "new");
  assert.equal(s.state().problems[0].field, "class");
});

test("a bad name isn't sent", () => {
  const { s, sent } = fixture();
  s.startNew();
  s.onMessage(CHOICES);
  sent.length = 0;
  s.create({ name: "Bra ven", class: "", account: "", password: "" });
  assert.equal(sent.length, 0);
  assert.match(s.state().error, /letters/);
});
