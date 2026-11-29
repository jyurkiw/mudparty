// The character editor's logic (#111, design §16): open a file, check it a moment after each
// change, save it as typed, and handle a file changed on disk meanwhile. Nothing here
// touches the page: index.html draws `state()` and passes the feed's messages in, and
// tests/page/editor.test.js drives it with a fake feed and clock.
"use strict";

/// How long typing must stop before the text is checked.
const CHECK_AFTER_MS = 400;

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

  /// Opens `name`'s file.
  open(name) {
    this.close();
    this.s = {
      name, rev: null, yaml: "", comments: false, passwordSet: false,
      dirty: false, status: "opening", problems: [], findings: [], checked: false,
      theirs: null, error: null,
    };
    this.send({ v: 1, type: "edit_open", name });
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
    });
  }

  /// The text as typed now.
  type(text) {
    if (!this.s) return;
    this.s.yaml = text;
    this.s.dirty = true;
    this.s.checked = false;
    this.s.status = this.s.theirs == null ? "ready" : "conflict";
    this.seq += 1;
    this.schedule();
    this.changed();
  }

  schedule() {
    if (this.cancel) this.cancel();
    this.cancel = this.later(() => {
      this.cancel = null;
      if (!this.s) return;
      this.checking = { seq: this.seq, yaml: this.s.yaml };
      if (this.s.theirs == null) this.s.status = "checking";
      this.send({ v: 1, type: "edit_check", name: this.s.name, yaml: this.s.yaml });
      this.changed();
    }, CHECK_AFTER_MS);
  }

  save() {
    const st = this.state();
    if (!st || !st.canSave) return;
    this.s.status = "saving";
    this.send({ v: 1, type: "edit_save", name: this.s.name, rev: this.s.rev, yaml: this.s.yaml });
    this.changed();
  }

  /// After a conflict: keep the typed text, to save over the file as it is now.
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

  /// After a conflict: load the file as it is now, dropping what was typed.
  takeTheirs() {
    if (!this.s || this.s.theirs == null) return;
    this.s.yaml = this.s.theirs;
    this.s.rev = this.s.theirsRev;
    this.s.theirs = null;
    this.s.dirty = false;
    this.s.checked = true;
    this.s.problems = [];
    this.s.status = "ready";
    this.seq += 1;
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
        s.comments = !!msg.comments;
        s.passwordSet = !!msg.password_set;
        s.dirty = false;
        s.checked = true;
        s.status = "ready";
        // What a file already on disk holds is checked once, for its findings.
        this.seq += 1;
        this.checking = { seq: this.seq, yaml: s.yaml };
        this.send({ v: 1, type: "edit_check", name: s.name, yaml: s.yaml });
        break;
      case "edit_checked": {
        // A save refused comes back as a check of the text saved.
        if (s.status === "saving") {
          s.status = "ready";
        } else if (!this.checking || this.checking.seq !== this.seq) {
          return true; // for text since changed
        }
        this.checking = null;
        s.problems = (msg.problems || []).map((t) => ({ field: problemField(t), why: problemWhy(t), text: t }));
        s.findings = msg.findings || [];
        s.checked = true;
        if (s.status === "checking") s.status = "ready";
        break;
      }
      case "edit_saved":
        s.rev = msg.rev;
        s.dirty = false;
        s.status = "saved";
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
          s.status = s.rev == null ? "failed" : "ready";
        }
        break;
      default:
        return false;
    }
    this.changed();
    return true;
  }
}

if (typeof module !== "undefined") module.exports = { EditorSession, problemField, problemWhy };
