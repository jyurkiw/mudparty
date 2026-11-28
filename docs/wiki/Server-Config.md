`mudparty.toml` sits at the top of the data root. It is TOML (every other file you write is YAML). The server reads it once at start, so restart the server after changing it. A setting the server doesn't know is an error, not ignored, so a typo can't pass unnoticed.

## The smallest file

Three things are required: the schema, where the game is, and where silvermere's database is.

```toml
schema = 1

[game]
host = "127.0.0.1"
port = 2323

[gamedata]
silvermere_db = "E:/silvermere-data/silvermere.db"
```

## Every setting

All but the required values are shown at their defaults, so a line you leave out means what it says here.

```toml
schema = 1                        # required; this mudparty reads schema 1
main_character = "Raijin"         # the character you play in MudPlay (no default)
logoff_timeout = "30s"            # how long each bot gets to log off when the server stops

[game]                            # required: the silvermere server
host = "127.0.0.1"
port = 2323

[listen]
client_hub = "127.0.0.1:7171"     # the web page and its feed
proxy = "127.0.0.1:2424"          # where MudPlay connects

[gamedata]                        # required
silvermere_db = "E:/silvermere-data/silvermere.db"

[stale]
target = "6s"                     # how old the leader's target may be and still be assisted
vitals = "15s"                    # read, not used yet
room = "30s"                      # read, not used yet

[logging]
file_size = "1MB"                 # roll a log file at this size
plain_files = 2                   # the live file and the one before it
zip_archives = 3                  # older files, zipped; the oldest is deleted
```

## Top level

| Setting | Default | Meaning |
|---|---|---|
| `schema` | required | The file format. Must be `1`. |
| `main_character` | none | The character you play yourself in MudPlay. Its card comes first on the web page and says it's played in MudPlay. It is also the character the proxy assumes when the account name you log in with matches no character file's `login.account`. Give it a character file too, with no `login`, so it never runs as a bot. |
| `logoff_timeout` | `"30s"` | When the server stops, each bot breaks off, sends `quit` and waits for the realm exit. After this long it drops the link instead. The game won't let a character quit mid-fight, so a bot that is fighting may need all of it. |

## `[game]` (required)

The silvermere server the bots connect to.

| Setting | Meaning |
|---|---|
| `host` | Its address, such as `"127.0.0.1"`, or a host name. |
| `port` | Its telnet port. silvermere's default is `2323`. |

## `[listen]`

Where mudparty listens.

| Setting | Default | Meaning |
|---|---|---|
| `client_hub` | `"127.0.0.1:7171"` | The web page, at `http://<client_hub>/`. The page has no login, so this must be a loopback address (`127.0.0.1` or `[::1]`); the server won't start otherwise. |
| `proxy` | `"127.0.0.1:2424"` | Where MudPlay connects: point MudPlay's connection here instead of at silvermere. Loopback only, like the page. See [Playing Through MudPlay](Playing-Through-MudPlay). |

The two must use different ports, and neither may use a port silvermere already listens on: `2323`, `8080` and `8088` on a default silvermere.

## `[gamedata]` (required)

| Setting | Meaning |
|---|---|
| `silvermere_db` | silvermere's SQLite database. A relative path is read from the data root. |

On first start the server imports rooms, exits, spells, classes and monsters from it into `gamedata/gamedata.sqlite`, and reads only that copy afterwards. `places compile` and `check` read it too (see [Places](Places)).

**To import again** after the world changes, stop the server, delete `gamedata/gamedata.sqlite`, and start it again. Recompile the room files as well.

Without game data, bots still log in but don't fight: a bot needs the game's monster names to tell a monster from a player.

## `[stale]`

When party information counts as too old to act on. Each is a [duration](Values#durations).

| Setting | Default | Meaning |
|---|---|---|
| `target` | `"6s"` | A bot with `assist_leader` attacks what the leader last attacked, but only if the leader did so this recently. |
| `vitals` | `"15s"` | Read, but nothing uses it yet. |
| `room` | `"30s"` | Read, but nothing uses it yet. |

## `[logging]`

How log files roll. See [Logs](Logs) for what each stream holds.

| Setting | Default | Meaning |
|---|---|---|
| `file_size` | `"1MB"` | A file rolls before a record would take it past this [size](Values#sizes). |
| `plain_files` | `2` | Plain files kept, the live one included. At least `1`. |
| `zip_archives` | `3` | Rolled files kept zipped after those. The oldest is deleted. |

Each stream can change any of the three in a table of its own: `[logging.server]`, `[logging.wire]`, `[logging.transcript]`, `[logging.decisions]` and `[logging.events]`. To keep more of the server log and less of the bulky wire capture:

```toml
[logging.server]
file_size = "4MB"
zip_archives = 10

[logging.wire]
zip_archives = 1
```
