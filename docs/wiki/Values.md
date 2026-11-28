The kinds of value the files take, wherever they appear.

## Durations

A number and a unit, with no space: `250ms`, `30s`, `5m`, `1h`. In TOML (`mudparty.toml`) they're in quotes: `logoff_timeout = "30s"`. In YAML quotes are optional: `look_every: 5s`.

| Unit | Is |
|---|---|
| `ms` | milliseconds |
| `s` | seconds |
| `m` | minutes |
| `h` | hours |

Only whole numbers: `90s`, not `1.5m`.

## Sizes

For log files: `512KB` or `1MB` (powers of 1024), or a plain number of bytes.

## Amounts

HP and MP lines (rest thresholds, `when` conditions, `hang_up_below`) are amounts:

| Written | Means |
|---|---|
| `50%` | half the maximum. 0% to 100%. |
| `40` | 40 points. 0 or more. |

A percentage needs the maximum, which the bot's statline gives it (`%H`, `%M`).

## Places

A room, wherever a file asks for one (`at:`, `lairs:`, `avoid.rooms`, a gear item's shop):

| Written | Is |
|---|---|
| `arena` | an alias from `places/<area>.local.yaml` |
| `weapons-shop` | a slug from the compiled room files |
| `dungeon:entrance` | a slug in another area |
| `"Newhaven, Weapons Shop"` | the game's name, while only one room has it |
| `1/2141` | the key: map 1, room 2141 |
| `{ room: 1/2150, name: "Newhaven, Arena" }` | the long form: the room by number, and the name it should have |

See [Places](Places#naming-a-room).

## Globs

Monster names in a `priority` rule are case-blind globs: `*` stands for any run of characters, so `"*kobold*"` takes `large kobold thief` and `"*rat"` takes `fat giant rat`. A name with no `*` must match the whole name.

## Paths

Paths in `mudparty.toml` may use forward slashes on Windows too: `"E:/silvermere-data/silvermere.db"`. A relative path is read from the data root.

## YAML tips

- A value that starts with `${`, `[`, `{`, `*` or `%`, or holds `: `, must be in quotes: `"${rest_below}"`, `"*kobold*"`.
- Every file starts with `schema: 1` (`places/<area>.local.yaml` and character files need it; routine files may leave it out).
- Every setting name is checked: a typo is an error naming it, never silently ignored.
