What mudparty doesn't do yet, and the open issues worth knowing about while you write files and test. Each links to its issue.

## Gotchas

| What | Why it matters | Issue |
|---|---|---|
| `fight_back` rarely fires | It answers only `<monster> moves to attack you!`; most attacks print the monster's own words. Name monsters in `priority` instead. | [#85](https://github.com/jyurkiw/mudparty/issues/85) |
| `priority: ["*"]` attacks shopkeepers | Shopkeepers and guards are monsters to the game. Name the monsters a bot should fight. | [#89](https://github.com/jyurkiw/mudparty/issues/89) |
| `melee` defaults to `none` | A bot with targeting rules but no `melee: a` and no `tiers` picks targets and never attacks, silently. | [#93](https://github.com/jyurkiw/mudparty/issues/93) |
| `.yml` files are ignored | Only `characters/*.yaml` (and `routines/*.yaml`) are read; a `.yml` file gets no card and no error. | [#93](https://github.com/jyurkiw/mudparty/issues/93) |
| `rest.start_when_any` defaults to nothing | A bot with no start line never rests by itself. | |
| A statline of `Off` | silvermere sends no prompt, so a bot can't finish logging in. Turn the statline on first. Fixed by [PR #138](https://github.com/jyurkiw/mudparty/pull/138), which counts the room after `E` as the game; this row goes when it merges. | [#50](https://github.com/jyurkiw/mudparty/issues/50) |
| Editing a running bot's file | Only a new `statline` applies at once; stop and start the bot for anything else. | [#94](https://github.com/jyurkiw/mudparty/issues/94) |
| `secrets.yaml` | Read only when the server starts: restart it after adding a password. | [#94](https://github.com/jyurkiw/mudparty/issues/94) |
| An attack sent twice | Just after `*Combat Engaged*`, now and then, which turns combat off for a moment. Kills still happen. | [#87](https://github.com/jyurkiw/mudparty/issues/87) |
| A torch that burns out | Replaced only at the next gear check, after a rest. | [#86](https://github.com/jyurkiw/mudparty/issues/86) |
| A circuit's HP line on the way | Checked as it sets off; a bot worn down on the way (by another lair it walks through) still goes in. | [#88](https://github.com/jyurkiw/mudparty/issues/88) |
| No fleeing | A bot fights to the end; a mortally wounded bot can't walk until it heals. | [#16](https://github.com/jyurkiw/mudparty/issues/16) |
| The room between walks | Not tracked: after a party drag, the last known room is stale until the next `/room`. | [#62](https://github.com/jyurkiw/mudparty/issues/62) |
| Training past the cap | A routine trains to `up_to` and fights on; it can't stop there. | [#82](https://github.com/jyurkiw/mudparty/issues/82) |
| Login timeouts | The 30 s step timeout and the reconnect waits are fixed, not settings. | [#31](https://github.com/jyurkiw/mudparty/issues/31) |

## Not built yet

| Feature | Issue |
|---|---|
| One bot running several characters together: the party director (1.2) | [#59](https://github.com/jyurkiw/mudparty/issues/59), [#54](https://github.com/jyurkiw/mudparty/issues/54) |
| Building character files from the web page, a validator for traps, and applying a changed file to a running bot without a logoff (1.1, goal [#95](https://github.com/jyurkiw/mudparty/issues/95)) | [#58](https://github.com/jyurkiw/mudparty/issues/58), [#93](https://github.com/jyurkiw/mudparty/issues/93), [#94](https://github.com/jyurkiw/mudparty/issues/94) |
| Building routines and places on the page, with the map (1.2) | [#71](https://github.com/jyurkiw/mudparty/issues/71) |
| A map on the web page | [#69](https://github.com/jyurkiw/mudparty/issues/69), [#70](https://github.com/jyurkiw/mudparty/issues/70), [#71](https://github.com/jyurkiw/mudparty/issues/71) |
| Walking paths and loops; MegaMud `.mp` paths | [#18](https://github.com/jyurkiw/mudparty/issues/18), [#13](https://github.com/jyurkiw/mudparty/issues/13) |
| Sweeps: visiting an area's rooms | [#68](https://github.com/jyurkiw/mudparty/issues/68) |
| A boss's early spawn window | [#80](https://github.com/jyurkiw/mudparty/issues/80) |
| Stealth openers (`stealth_opener` is read, not used) and the Avenger's VANISH | [#11](https://github.com/jyurkiw/mudparty/issues/11), [#17](https://github.com/jyurkiw/mudparty/issues/17) |
| Character sheets on the page | [#10](https://github.com/jyurkiw/mudparty/issues/10) |
| `#switch` between characters in MudPlay | [#22](https://github.com/jyurkiw/mudparty/issues/22) |
| The interactive terminal client | [#8](https://github.com/jyurkiw/mudparty/issues/8) |
| Snapshots for bug reports, and a log viewer on the page | [#14](https://github.com/jyurkiw/mudparty/issues/14), [#15](https://github.com/jyurkiw/mudparty/issues/15) |
| Stale-information badges (`[stale] vitals` and `room` are read, not used) | [#12](https://github.com/jyurkiw/mudparty/issues/12) |
| Other realms than silvermere | [#20](https://github.com/jyurkiw/mudparty/issues/20) |
| A web login, for opening the page beyond this machine | [#21](https://github.com/jyurkiw/mudparty/issues/21) |

The full list is in the [issues](https://github.com/jyurkiw/mudparty/issues).
