// The editor's form tabs (#112, design §16.1-16.2): the forms edit the parsed file (the
// server's JSON of it), are checked as they change, and save it rewritten; moving to the
// YAML tab shows the forms' changes, and back reads the text. Run by `node --test`.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const {
  EditorSession, ruleView, ruleFrom, castable, unformed, move,
} = require("../../static/editor.js");

function fixture() {
  const sent = [];
  const timers = [];
  const s = new EditorSession({
    send: (m) => sent.push(m),
    later: (fn) => { const t = { fn, live: true }; timers.push(t); return () => { t.live = false; }; },
    changed: () => {},
  });
  const fire = () => {
    const due = timers.filter((t) => t.live);
    timers.length = 0;
    due.forEach((t) => { t.live = false; t.fn(); });
  };
  return { s, sent, fire };
}

const CONFIG = {
  schema: 1, name: "Braven", class: "Warrior", autostart: false,
  login: { account: "Braven", steps: "default-silvermere", takeover: true },
  statline: "[HP=%h/%H,MA=%m/%M]:%r", statline_restore: true,
  party: { leader: "Artemis", invite_by_injection: false, role: "member" },
  remote: { allow: ["Artemis"], channels: ["telepath"], warn_denied: false },
  automation: { combat: true, nuke: true, rest: true },
  combat: { targeting: ["kill_order", { priority: ["giant rat"] }, { assist_leader: false }],
            tiers: [], room_tiers: [], melee: "none", by_level: [] },
  rest: { start_when_any: { hp: "50%" }, stop_when_all: { hp: "100%", mp: "100%" },
          command: "rest", tell_leader: true },
  unattended: {}, gear: [],
};

function opened(s) {
  s.open("Braven");
  s.onMessage({ v: 1, type: "edit", name: "Braven", rev: "r1", yaml: "schema: 1\nname: Braven\n",
                comments: false, password_set: false, config: CONFIG });
}

test("the forms start from the parsed file", () => {
  const { s } = fixture();
  opened(s);
  const st = s.state();
  assert.equal(st.tab, "character");
  assert.deepEqual(st.config, CONFIG);
});

test("a form change is checked as the parsed file, and saved rewritten", () => {
  const { s, sent, fire } = fixture();
  opened(s);
  sent.length = 0;
  s.edit((c) => { c.combat.melee = "a"; });
  assert.equal(s.state().config.combat.melee, "a");
  assert.equal(s.state().dirty, true);
  fire();
  const check = sent.at(-1);
  assert.equal(check.type, "edit_check");
  assert.equal(check.config.combat.melee, "a");
  assert.equal(check.yaml, undefined);
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "schema: 1\n# rewritten\n",
                config: check.config, problems: [], findings: [] });
  // The YAML a save would write follows the forms.
  assert.equal(s.state().yaml, "schema: 1\n# rewritten\n");
  s.save();
  const save = sent.at(-1);
  assert.equal(save.type, "edit_save");
  assert.equal(save.config.combat.melee, "a");
  assert.equal(save.rev, "r1");
  assert.equal(save.yaml, undefined);
});

test("a form edit never changes the file it was given", () => {
  const { s } = fixture();
  opened(s);
  s.edit((c) => { c.party.leader = "Grond"; });
  assert.equal(CONFIG.party.leader, "Artemis");
});

test("the password goes with a form save, and only then", () => {
  const { s, sent, fire } = fixture();
  opened(s);
  s.setPassword("hunter2");
  assert.equal(s.state().dirty, true);
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "x", config: CONFIG, problems: [], findings: [] });
  s.save();
  assert.equal(sent.at(-1).password, "hunter2");
  s.onMessage({ v: 1, type: "edit_saved", name: "Braven", rev: "r2" });
  assert.equal(s.state().password, "", "a password isn't kept after it's saved");
  assert.equal(s.state().passwordSet, true);
});

test("a file with comments warns before a form save", () => {
  const { s, sent, fire } = fixture();
  s.open("Braven");
  s.onMessage({ v: 1, type: "edit", name: "Braven", rev: "r1", yaml: "# mine\nschema: 1\n",
                comments: true, password_set: true, config: CONFIG });
  s.edit((c) => { c.combat.melee = "a"; });
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "x", config: CONFIG, problems: [], findings: [] });
  assert.equal(s.state().losesComments, true);
  sent.length = 0;
  s.save();
  assert.equal(sent.length, 0, "not without saying yes");
  s.save({ loseComments: true });
  assert.equal(sent.at(-1).type, "edit_save");
});

test("moving to the YAML tab shows the forms' changes; back reads the text", () => {
  const { s, sent, fire } = fixture();
  opened(s);
  s.edit((c) => { c.combat.melee = "a"; });
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "melee: a\n", config: null, problems: [], findings: [] });
  s.setTab("yaml");
  assert.equal(s.state().tab, "yaml");
  assert.equal(s.state().yaml, "melee: a\n");
  // Typed in the YAML tab: checked as text, and the forms follow once it reads.
  s.type("schema: 1\nname: Braven\ncombat:\n  melee: kick\n");
  fire();
  assert.equal(sent.at(-1).yaml, "schema: 1\nname: Braven\ncombat:\n  melee: kick\n");
  const parsed = JSON.parse(JSON.stringify(CONFIG));
  parsed.combat.melee = "kick";
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "", config: parsed, problems: [], findings: [] });
  s.setTab("combat");
  assert.equal(s.state().tab, "combat");
  assert.equal(s.state().config.combat.melee, "kick");
});

test("text that doesn't read keeps the YAML tab open, saying why", () => {
  const { s, fire } = fixture();
  opened(s);
  s.setTab("yaml");
  s.type("name: [\n");
  fire();
  s.onMessage({ v: 1, type: "edit_checked", name: "Braven", yaml: "", config: null,
                problems: ["characters/Braven.yaml: did not find expected node content"], findings: [] });
  s.setTab("rest");
  assert.equal(s.state().tab, "yaml");
  assert.match(s.state().tabNote, /doesn't read/);
});

test("the forms' choices come from the server, once", () => {
  const { s } = fixture();
  opened(s);
  assert.equal(s.state().choices, null);
  const choices = { v: 1, type: "choices", name: "Braven", classes: [{ name: "Warrior", magery: 0, magelvl: 0 }],
                    spells: [], monsters: ["giant rat"], items: [], routines: [], characters: ["Braven"], unfiled: [] };
  assert.equal(s.onMessage(choices), true);
  assert.deepEqual(s.state().choices.monsters, ["giant rat"]);
});

test("a targeting rule as the forms show it, and back", () => {
  assert.deepEqual(ruleView("kill_order"), { rule: "kill_order", on: true, names: [] });
  assert.deepEqual(ruleView({ assist_leader: false }), { rule: "assist_leader", on: false, names: [] });
  assert.deepEqual(ruleView({ priority: ["giant rat", "kobold*"] }),
    { rule: "priority", on: true, names: ["giant rat", "kobold*"] });
  assert.equal(ruleFrom({ rule: "kill_order", on: true, names: [] }), "kill_order");
  assert.deepEqual(ruleFrom({ rule: "fight_back", on: false, names: [] }), { fight_back: false });
  assert.deepEqual(ruleFrom({ rule: "priority", on: true, names: ["a", " ", "b"] }), { priority: ["a", "b"] });
});

test("rules move up and down in order", () => {
  assert.deepEqual(move(["a", "b", "c"], 2, -1), ["a", "c", "b"]);
  assert.deepEqual(move(["a", "b", "c"], 0, -1), ["a", "b", "c"]);
  assert.deepEqual(move(["a", "b", "c"], 0, 1), ["b", "a", "c"]);
});

test("the spells offered are those the class can cast", () => {
  const spells = [
    { short: "mmis", magery: 1, magelvl: 1, mana: 1 },
    { short: "fbol", magery: 1, magelvl: 3, mana: 8 },
    { short: "minh", magery: 2, magelvl: 1, mana: 2 },
    { short: "rmis", magery: 0, magelvl: 0, mana: 1 },
  ];
  assert.deepEqual(castable(spells, { name: "Warlock", magery: 1, magelvl: 2 }).map((s) => s.short), ["mmis"]);
  assert.deepEqual(castable(spells, { name: "Warrior", magery: 0, magelvl: 0 }), []);
  // No class picked: every spell a class could cast.
  assert.deepEqual(castable(spells, null).map((s) => s.short), ["mmis", "fbol", "minh"]);
});

test("settings without a form are named, so a form save is known to keep them", () => {
  assert.deepEqual(unformed(CONFIG), []);
  const c = JSON.parse(JSON.stringify(CONFIG));
  c.statline = "[%h]:";
  c.login.steps = [{ wait: "Name:", send: "x" }];
  c.combat.stealth_opener = { spell: "bstab", require: "sneaking" };
  c.unattended = { hang_up_below: "20%" };
  c.routine = { name: "mine", do: [] };
  assert.deepEqual(unformed(c), ["statline", "login.steps", "combat.stealth_opener", "unattended", "routine (written in the file)"]);
});
