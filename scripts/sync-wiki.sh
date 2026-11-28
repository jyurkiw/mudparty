#!/usr/bin/env bash
# Makes a clone of the wiki match docs/wiki exactly: every page added or changed, and every
# page that's gone from docs/wiki removed. Only the wiki's .git is kept. Used by
# .github/workflows/wiki.yml; runnable by hand to see what a publish would do:
#
#   scripts/sync-wiki.sh docs/wiki ../mudparty.wiki && git -C ../mudparty.wiki status
set -euo pipefail

src=${1:?usage: sync-wiki.sh <docs/wiki> <wiki clone>}
dst=${2:?usage: sync-wiki.sh <docs/wiki> <wiki clone>}
[ -d "$dst/.git" ] || { echo "sync-wiki: $dst isn't a git clone" >&2; exit 1; }

# Everything in the clone but its .git, then a fresh copy of docs/wiki.
find "$dst" -mindepth 1 -maxdepth 1 ! -name .git -exec rm -rf {} +
cp -R "$src"/. "$dst"/
