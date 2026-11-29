// The editor's YAML tab (#111, design §16.2): EditorSession, the editor's logic without the
// page around it, driven through a fake feed and clock. Run by `node --test`, from
// tests/page.rs.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { EditorSession, problemField } = require("../../static/editor.js");

/// A session whose sent messages and timers are kept for the test to read and fire.
function fixture() {
  const sent = [];
  const timers = [];
  const changes = [];
  const s = new EditorSession({
    send: (m) => sent.push(m),
    later: (fn, ms) => {
      const t = { fn, ms, live: true };
      timers.push(t);
      return () => { t.live = false; };
    },
    changed: () => changes.push(s.state()),
  });
  const fire = () => {
    const due = timers.filter((t) => t.live);
    timers.length = 0;
    due.forEach((t) => { t.live = false; t.fn(); });
  };
  return { s, sent, timers, fire, changes };
}

const OPENED = {
  v: 1, type: "edit", name: "Braven", rev: "r1",
  yaml: "schema: 1\nname: Braven\n", comments: true, password_set: false, config: {},
};

test("opening asks the server for the file and shows it", () => {
  const { s, sent } = fixture();
  s.open("Braven");
  assert.deepEqual(sent, [
    { v: 1, type: "edit_open", name: "Braven" },
    { v: 1, type: "edit_choices", name: "Braven" },
  ]);
  assert.equal(s.state().status, "opening");
  assert.equal(s.onMessage(OPENED), true);
  const st = s.state();
  assert.equal(st.yaml, OPENED.yaml);
  assert.equal(st.rev, "r1");
  assert.equal(st.comments, true);
  assert.equal(st.dirty, false);
  assert.equal(st.status, "ready");
});

test("a message for another character, or no editor, isn't taken", () => {
  const { s } = fixture();
  assert.equal(s.onMessage(OPENED), false);
  s.open("Grond");
  assert.equal(s.onMessage(OPENED), false);
  assert.equal(s.onMessage({ v: 1, type: "party", members: [] }), false);
});

test("typing is checked a moment after it stops, once", () => {
  const { s, sent, timers, fire } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  sent.length = 0;
  s.type("schema: 1\nname: Braven\nc");
  s.type("schema: 1\nname: Braven\ncombat: {}\n");
  assert.equal(s.state().dirty, true);
  assert.equal(sent.length, 0, "nothing goes until typing stops");
  assert.ok(timers.filter((t) => t.live).length === 1, "one check waiting");
  fire();
  assert.deepEqual(sent, [{ v: 1, type: "edit_check", name: "Braven", yaml: "schema: 1\nname: Braven\ncombat: {}\n" }]);
  assert.equal(s.state().status, "checking");
});

test("a problem and a finding come back, each at its field", () => {
  const { s, fire } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  s.type("schema: 1\nname: Braven\ncombat:\n  melee: 3\n");
  fire();
  s.onMessage({
    v: 1, type: "edit_checked", name: "Braven", yaml: "",
    problems: ["characters/Braven.yaml: combat.melee: invalid type: integer `3`, expected a string"],
    findings: [{ level: "note", file: "characters/Braven.yaml", field: "rest.start_when_any", why: "never rests" }],
  });
  const st = s.state();
  assert.equal(st.status, "ready");
  assert.deepEqual(st.problems.map((p) => p.field), ["combat.melee"]);
  assert.match(st.problems[0].why, /invalid type/);
  assert.equal(st.findings[0].level, "note");
  assert.equal(st.canSave, false, "a problem blocks the save");
});

test("an answer to an older check is dropped", () => {
  const { s, sent, fire } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  s.type("a: 1\n");
  fire();
  s.type("schema: 1\nname: Braven\n#\n");
  // The first check's answer arrives after the second change.
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "a: 1\n",
    problems: ["characters/Braven.yaml: unknown field `a`"], findings: [] });
  assert.deepEqual(s.state().problems, [], "not for the text as it is now");
  fire();
  assert.equal(sent.at(-1).yaml, "schema: 1\nname: Braven\n#\n");
});

test("the field is read from a check problem's text", () => {
  assert.equal(problemField("characters/Braven.yaml: combat.tiers[0].spell: no spell"), "combat.tiers[0].spell");
  assert.equal(problemField("characters/Braven.yaml: schema 2 isn't one this server reads"), "");
  assert.equal(problemField("the forms' file doesn't read: x"), "");
});

test("saving sends the text as typed, against the revision it opened at", () => {
  const { s, sent, fire } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  s.type("schema: 1\nname: Braven  # mine\n");
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "", problems: [], findings: [] });
  assert.equal(s.state().canSave, true);
  sent.length = 0;
  s.save();
  assert.deepEqual(sent, [{ v: 1, type: "edit_save", name: "Braven", rev: "r1", yaml: "schema: 1\nname: Braven  # mine\n" }]);
  assert.equal(s.state().status, "saving");
  s.onMessage({ v: 1, type: "edit_saved", name: "Braven", rev: "r2" });
  const st = s.state();
  assert.equal(st.rev, "r2");
  assert.equal(st.dirty, false);
  assert.equal(st.status, "saved");
});

test("a save refused for a problem shows it", () => {
  const { s, fire } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  s.type("schema: 1\nname: Braven\n");
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "", problems: [], findings: [] });
  s.save();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "",
    problems: ["characters/Braven.yaml: gear[0]: no shop sells \"x\""], findings: [] });
  assert.equal(s.state().status, "ready");
  assert.equal(s.state().problems[0].field, "gear[0]");
});

test("a file changed on disk since it opened is a conflict, kept side by side", () => {
  const { s, sent, fire } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  s.type("schema: 1\nname: Braven\n# mine\n");
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "", problems: [], findings: [] });
  s.save();
  s.onMessage({ v: 1, type: "edit_conflict", name: "Braven", rev: "r9", yaml: "schema: 1\nname: Braven\n# theirs\n" });
  let st = s.state();
  assert.equal(st.status, "conflict");
  assert.equal(st.theirs, "schema: 1\nname: Braven\n# theirs\n");
  assert.equal(st.yaml, "schema: 1\nname: Braven\n# mine\n", "what was typed stays");
  assert.equal(st.canSave, false);
  // Saving over theirs: the new revision, the typed text.
  s.keepMine();
  st = s.state();
  assert.equal(st.rev, "r9");
  assert.equal(st.theirs, null);
  sent.length = 0;
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "", problems: [], findings: [] });
  s.save();
  assert.equal(sent.at(-1).rev, "r9");
});

test("taking theirs after a conflict loads it, with its revision", () => {
  const { s, fire } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  s.type("x\n");
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "", problems: [], findings: [] });
  s.save();
  s.onMessage({ v: 1, type: "edit_conflict", name: "Braven", rev: "r9", yaml: "theirs\n" });
  s.takeTheirs();
  const st = s.state();
  assert.equal(st.yaml, "theirs\n");
  assert.equal(st.rev, "r9");
  assert.equal(st.dirty, false);
  assert.equal(st.status, "ready");
});

test("a refusal from the server for this editor is shown", () => {
  const { s } = fixture();
  s.open("Nobody");
  assert.equal(s.onMessage({ v: 1, type: "result", name: "Nobody", ok: false, order: "edit_open", message: "Nobody has no file" }), true);
  assert.equal(s.state().status, "failed");
  assert.equal(s.state().error, "Nobody has no file");
  // A result for an order isn't the editor's.
  assert.equal(s.onMessage({ v: 1, type: "result", name: "Nobody", ok: false, order: "reload", message: "x" }), false);
});

test("closing with unsaved changes asks first; closed, nothing more is taken", () => {
  const { s } = fixture();
  s.open("Braven");
  s.onMessage(OPENED);
  assert.equal(s.mayClose(), true);
  s.type("changed\n");
  assert.equal(s.mayClose(), false);
  s.close();
  assert.equal(s.onMessage(OPENED), false);
});
