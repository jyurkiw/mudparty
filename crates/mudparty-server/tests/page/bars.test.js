// The HP and MP bars (#96): a known maximum fills the bar to the right share; an unknown one
// doesn't claim a full bar. Run by `node --test`, from tests/page.rs.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { barFill } = require("../../static/bars.js");

test("a known maximum fills the bar to its share", () => {
  assert.deepEqual(barFill("hp", 30, 40), { pct: 75, label: "HP 30/40", title: null, known: true });
});

test("the fill stays between empty and full", () => {
  assert.equal(barFill("hp", 50, 40).pct, 100);
  assert.equal(barFill("hp", -5, 40).pct, 0);
});

test("with no maximum the bar is empty, and says why", () => {
  // The main character in MudPlay, whose statline shows no maximum: 32 of 39 HP was drawn full.
  const b = barFill("hp", 32, null);
  assert.equal(b.pct, 0);
  assert.equal(b.known, false);
  assert.equal(b.label, "HP 32");
  assert.match(b.title, /maximum isn't known/);
});

test("a maximum read off the character sheet is used, and says so", () => {
  const b = barFill("mp", 6, 10, "sheet");
  assert.equal(b.pct, 60);
  assert.equal(b.label, "MP 6/10");
  assert.match(b.title, /sheet/);
});

test("nothing to draw without a value", () => {
  assert.equal(barFill("mp", null, null), null);
});
