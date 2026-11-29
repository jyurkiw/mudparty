// The character editor's logic (#111, #112, design §16): open a file, edit it as text (the
// YAML tab) or through forms (the parsed file, the server's JSON of it), check it a moment
// after each change, save it, and handle a file changed on disk meanwhile. Nothing here
// touches the page: index.html draws `state()` and passes the feed's messages in, and
// tests/page/*.test.js drive it with a fake feed and clock.
"use strict";

/// How long typing must stop before the text is checked.
const CHECK_AFTER_MS = 400;

/// The form tabs, in order, then the YAML tab.
const TABS = ["character", "login", "combat", "rest", "party", "gear", "routine", "yaml"];

/// The field a `check` problem names: `characters/Braven.yaml: combat.melee: why` gives
/// `combat.melee`; one about the file as a whole gives "".
function problemField(text) {
  const parts = String(text).split(": ");
  if (parts.length < 3 || !/\.ya?ml$/.test(parts[0])) return "";
  const field = parts[1];
  // A field is a path of names and indexes, never a sentence.
  return /^[A-Za-z_][\w.]*(\[\d+\][\w.]*)*$/.test(field) ? field : "";
}

/// What a problem's text says, without its file and field.
function problemWhy(text) {
  const field = problemField(text);
  const parts = String(text).split(": ");
  if (/\.ya?ml$/.test(parts[0])) parts.shift();
  if (field) parts.shift();
  return parts.join(": ");
}

/// A targeting rule as the forms show it: `kill_order`, `{ assist_leader: false }` or
/// `{ priority: [names] }` (as the file writes them) become `{ rule, on, names }`.
function ruleView(r) {
  if (typeof r === "string") return { rule: r, on: true, names: [] };
  const [rule, value] = Object.entries(r)[0];
  if (rule === "priority") return { rule, on: true, names: [...value] };
  return { rule, on: value !== false, names: [] };
}

/// A rule from the forms, written as the file writes it.
function ruleFrom(v) {
  if (v.rule === "priority") {
    return { priority: v.names.map((n) => n.trim()).filter(Boolean) };
  }
  return v.on ? v.rule : { [v.rule]: false };
}

/// `list` with item `i` moved by `by` (-1 up, 1 down), as a new list.
function move(list, i, by) {
  const j = i + by;
  const out = [...list];
  if (j < 0 || j >= out.length) return out;
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

/// The spells a class can cast: its kind of magic, within how far into it the class goes.
/// With no class, every spell some class could cast.
function castable(spells, cls) {
  return spells.filter((s) => s.magery !== 0
    && (!cls || (cls.magery !== 0 && s.magery === cls.magery && s.magelvl <= cls.magelvl)));
}

/// The settings a file sets that have no form yet (design §16.1): saving a form keeps them.
function unformed(c) {
  const out = [];
  if (c.statline != null && c.statline !== "[HP=%h/%H,MA=%m/%M]:%r") out.push("statline");
  if (c.login && c.login.steps != null && c.login.steps !== "default-silvermere") out.push("login.steps");
  if (c.combat && c.combat.stealth_opener) out.push("combat.stealth_opener");
  const hang = c.unattended && c.unattended.hang_up_below;
  if (hang != null && hang !== "30%") out.push("unattended");
  if (c.routine && typeof c.routine === "object" && !("use" in c.routine)) {
    out.push("routine (written in the file)");
  }
  return out;
}

/// A new character's file (#113): its name, a class if given, and a login for the account
/// (the name, if none is given).
function newConfig({ name, class: cls, account }) {
  const c = { schema: 1, name };
  if (cls) c.class = cls;
  c.login = { account: (account || "").trim() || name, steps: "default-silvermere", takeover: true };
  return c;
}

/// Why `name` can't be a new character's, or null: letters only, as the game's first names
/// are, and no file of that name already.
function nameProblem(name, existing) {
  const n = (name || "").trim();
  if (!n) return "a new character needs a name";
  if (!/^[A-Za-z]{1,30}$/.test(n)) return "a name is letters only, as the game's first names are";
  if (existing.some((e) => e.toLowerCase() === n.toLowerCase())) return `${n} already has a file`;
  return null;
}

class EditorSession {
  /// `send(msg)` puts a message on the feed; `later(fn, ms)` runs fn after ms and returns a
  /// cancel function; `changed()` is called after each change of state.
  constructor({ send, later, changed }) {
    this.send = send;
    this.later = later;
    this.changed = changed || (() => {});
    this.cancel = null;
    this.s = null;
    // Each change is numbered, so an answer to an older check can be told apart.
    this.seq = 0;
    this.checking = null;
  }

  /// New character (#113): the form for a name, class, account and password, with the
  /// choices (and the characters in silvermere's database with no file yet).
  startNew() {
    this.close();
    this.s = this.blank("");
    this.s.status = "new";
    this.send({ v: 1, type: "edit_choices", name: "" });
    this.changed();
  }

  /// Saves the new file, with no revision; once saved, the editor opens it on its tabs.
  create(fields) {
    if (!this.s || (this.s.status !== "new" && this.s.status !== "creating")) return;
    const existing = this.s.choices ? this.s.choices.characters : [];
    const why = nameProblem(fields.name, existing);
    if (why) {
      this.s.error = why;
      this.changed();
      return;
    }
    const name = fields.name.trim();
    this.s.name = name;
    this.s.status = "creating";
    this.s.error = null;
    this.s.problems = [];
    const msg = { v: 1, type: "edit_save", name, config: newConfig(Object.assign({}, fields, { name })) };
    if (fields.password) msg.password = fields.password;
    this.send(msg);
    this.changed();
  }

  /// A session's state with nothing loaded.
  blank(name) {
    return {
      name, rev: null, yaml: "", config: null, comments: false, passwordSet: false,
      password: "", dirty: false, status: "opening", problems: [], findings: [],
      checked: false, theirs: null, error: null, tab: "character", tabNote: null,
      // What the last change edited: the text ("yaml") or the forms ("config").
      source: "yaml", configStale: false, choices: null,
    };
  }

  /// Opens `name`'s file.
  open(name) {
    this.close();
    this.s = this.blank(name);
    this.send({ v: 1, type: "edit_open", name });
    // The forms' pickers: classes, spells, monsters, items, routines, characters.
    this.send({ v: 1, type: "edit_choices", name });
    this.changed();
  }

  close() {
    if (this.cancel) this.cancel();
    this.cancel = null;
    this.s = null;
    this.checking = null;
  }

  /// Unsaved changes would be lost.
  mayClose() {
    return !this.s || !this.s.dirty;
  }

  /// What the page draws.
  state() {
    if (!this.s) return null;
    const s = this.s;
    return Object.assign({}, s, {
      canSave: s.status === "ready" && s.dirty && s.checked && s.problems.length === 0
        && s.theirs == null,
      losesComments: s.comments && s.source === "config",
    });
  }

  /// A change made: checked once typing or clicking stops.
  touched() {
    this.s.dirty = true;
    this.s.checked = false;
    this.s.status = this.s.theirs == null ? "ready" : "conflict";
    this.seq += 1;
    this.schedule();
    this.changed();
  }

  /// The text as typed now (the YAML tab).
  type(text) {
    if (!this.s) return;
    this.s.yaml = text;
    this.s.source = "yaml";
    this.touched();
  }

  /// A form's change: `fn` edits a copy of the parsed file.
  edit(fn) {
    if (!this.s || !this.s.config) return;
    const c = JSON.parse(JSON.stringify(this.s.config));
    fn(c);
    this.s.config = c;
    this.s.source = "config";
    this.touched();
  }

  /// The account's password, sent with the next save (and never shown again).
  setPassword(p) {
    if (!this.s) return;
    this.s.password = p;
    this.touched();
  }

  /// Moves to a tab. A form tab needs the text to read; if it doesn't, the YAML tab stays.
  setTab(tab) {
    if (!this.s || !TABS.includes(tab)) return;
    this.s.tabNote = null;
    if (tab !== "yaml" && (this.s.configStale || !this.s.config)) {
      this.s.tab = "yaml";
      this.s.tabNote = "The text doesn't read, so the forms can't show it: fix it here first.";
    } else {
      this.s.tab = tab;
    }
    this.changed();
  }

  schedule() {
    if (this.cancel) this.cancel();
    this.cancel = this.later(() => {
      this.cancel = null;
      if (!this.s) return;
      this.checking = { seq: this.seq };
      if (this.s.theirs == null) this.s.status = "checking";
      this.send(Object.assign({ v: 1, type: "edit_check", name: this.s.name }, this.body()));
      this.changed();
    }, CHECK_AFTER_MS);
  }

  /// The file as the last change has it: the forms' parsed file, or the text.
  body() {
    return this.s.source === "config" ? { config: this.s.config } : { yaml: this.s.yaml };
  }

  /// Saves. A form save rewrites the file, so one with comments needs `loseComments`.
  save(opts = {}) {
    const st = this.state();
    if (!st || !st.canSave) return;
    if (st.losesComments && !opts.loseComments) return;
    this.s.status = "saving";
    const msg = Object.assign({ v: 1, type: "edit_save", name: this.s.name, rev: this.s.rev }, this.body());
    if (this.s.password) msg.password = this.s.password;
    this.s.sentPassword = !!this.s.password;
    this.send(msg);
    this.changed();
  }

  /// After a conflict: keep the edits, to save over the file as it is now.
  keepMine() {
    if (!this.s || this.s.theirs == null) return;
    this.s.theirs = null;
    this.s.rev = this.s.theirsRev;
    this.s.checked = false;
    this.s.status = "ready";
    this.seq += 1;
    this.schedule();
    this.changed();
  }

  /// After a conflict: load the file as it is now, dropping the edits.
  takeTheirs() {
    if (!this.s || this.s.theirs == null) return;
    this.s.yaml = this.s.theirs;
    this.s.rev = this.s.theirsRev;
    this.s.theirs = null;
    this.s.dirty = false;
    this.s.problems = [];
    this.s.source = "yaml";
    this.s.status = "ready";
    // Its parsed file, for the forms, comes with the check.
    this.seq += 1;
    this.s.checked = false;
    this.schedule();
    this.s.dirty = false;
    this.changed();
  }

  /// A message from the feed; true when it was the editor's.
  onMessage(msg) {
    const s = this.s;
    if (!s || msg.name !== s.name) return false;
    switch (msg.type) {
      case "edit":
        s.rev = msg.rev;
        s.yaml = msg.yaml;
        s.config = msg.config || null;
        s.configStale = !msg.config;
        s.comments = !!msg.comments;
        s.passwordSet = !!msg.password_set;
        s.dirty = false;
        s.checked = true;
        s.status = "ready";
        s.source = "yaml";
        s.tab = msg.config ? s.tab : "yaml";
        // What a file already on disk holds is checked once, for its findings.
        this.seq += 1;
        this.checking = { seq: this.seq };
        this.send({ v: 1, type: "edit_check", name: s.name, yaml: s.yaml });
        break;
      case "edit_checked": {
        if (s.status === "creating") {
          // The new file was refused for a problem: the form stays, saying why.
          s.status = "new";
          s.problems = (msg.problems || []).map((t) => ({ field: problemField(t), why: problemWhy(t), text: t }));
          break;
        }
        // A save refused comes back as a check of what was saved.
        if (s.status === "saving") {
          s.status = "ready";
        } else if (!this.checking || this.checking.seq !== this.seq) {
          return true; // for an edit since changed
        }
        this.checking = null;
        s.problems = (msg.problems || []).map((t) => ({ field: problemField(t), why: problemWhy(t), text: t }));
        s.findings = msg.findings || [];
        s.checked = true;
        if (s.source === "config") {
          // The YAML tab shows what a save would write.
          if (msg.yaml) s.yaml = msg.yaml;
        } else if (msg.config) {
          // The forms follow the text.
          s.config = msg.config;
          s.configStale = false;
        } else if (s.problems.length) {
          s.configStale = true;
        }
        if (s.status === "checking") s.status = "ready";
        break;
      }
      case "edit_saved":
        if (s.status === "creating") {
          // Made: open it on its tabs.
          this.open(s.name);
          return true;
        }
        s.rev = msg.rev;
        s.dirty = false;
        s.status = "saved";
        if (s.sentPassword) s.passwordSet = true;
        s.password = "";
        s.sentPassword = false;
        break;
      case "choices":
        s.choices = msg;
        break;
      case "edit_conflict":
        s.theirs = msg.yaml;
        s.theirsRev = msg.rev;
        s.status = "conflict";
        break;
      case "result":
        if (!String(msg.order || "").startsWith("edit_")) return false;
        if (!msg.ok) {
          s.error = msg.message;
          if (s.status === "creating") s.status = "new";
          else s.status = s.rev == null ? "failed" : "ready";
        }
        break;
      default:
        return false;
    }
    this.changed();
    return true;
  }
}

if (typeof module !== "undefined") {
  module.exports = {
    EditorSession, TABS, problemField, problemWhy, ruleView, ruleFrom, move, castable, unformed,
    newConfig, nameProblem,
  };
}
