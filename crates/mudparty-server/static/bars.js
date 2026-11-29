// The HP and MP bars (#96), apart from the page so Node can test them. A bar fills to the
// value's share of its maximum; with no maximum known it stays empty rather than claiming
// a full bar, and says why.
"use strict";

/// What a bar shows: `kind` is "hp" or "mp"; `from` is "sheet" when the maximum was read off
/// the character sheet rather than the prompt. None without a value.
function barFill(kind, cur, max, from) {
  if (cur == null) return null;
  const name = kind.toUpperCase();
  if (!max) {
    return {
      pct: 0,
      label: `${name} ${cur}`,
      title: `The ${name} maximum isn't known: the prompt doesn't show it, and the sheet hasn't been read.`,
      known: false,
    };
  }
  return {
    pct: Math.max(0, Math.min(100, (cur * 100) / max)),
    label: `${name} ${cur}/${max}`,
    title: from === "sheet"
      ? `The maximum is from the character sheet, as last read: the prompt doesn't show it.`
      : null,
    known: true,
  };
}

if (typeof module !== "undefined") module.exports = { barFill };
