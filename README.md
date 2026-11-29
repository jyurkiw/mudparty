# mudparty

A party client and server for MajorMUD on [silvermere](https://github.com/jyurkiw/silvermere).
You play your main character in MudPlay. mudparty runs the rest of the party as headless
bots, each with its own link to the game. The bots log in, join your party, fight with
spells planned by level, rest and tell you to wait, and answer MegaMud-style @ commands.
A web page shows the whole party and lets you order the bots around.

**[The wiki](https://github.com/jyurkiw/mudparty/wiki)** covers every setting and every
script you write by hand, with worked examples: a party you lead from MudPlay, and a bot
that plays Newhaven alone. Its pages live in [docs/wiki](docs/wiki): change them there, in a
pull request, and they're published to the wiki when it merges. Edits made in the wiki itself
are overwritten. The design is in [design/architecture.md](design/architecture.md), and
progress is tracked in this repository's issues.

## Status

Headless bots, combat, resting, party join, @ commands, logs and the web page work, and
MudPlay can play through the proxy. A bot can run a character through a routine by
itself: [`examples/newhaven`](examples/newhaven) gears a new Warrior up, trains it to level
3, and has it fight in the arena, rest when hurt, and hunt the cave bear (see
[An example: Newhaven](#an-example-newhaven)). Characters are set up on the web page: New
character, an editor with forms and a YAML tab, a validator that shows each file's traps on
its card, and a reload that applies an edited file to a running bot without logging it off.
Still to come: `#` commands and typing from the web page through the proxy, the interactive
terminal client, and path translation. A few settings for those already read in `mudparty.toml` (below), but nothing
uses them yet.

## Building

You need Rust. [rust-toolchain.toml](rust-toolchain.toml) pins the version silvermere
builds with (1.100.0), and `rustup` fetches it for you.

```powershell
cargo build --release
```

The server is `target/release/mudparty-server`.

## The data root

The server keeps everything in one folder, the *data root*:

```
<data root>/
  mudparty.toml          the server's config (below)
  secrets.yaml           account passwords
  characters/
    <Name>.yaml          one file per character, named after it
  routines/
    <name>.yaml          what a solo bot does, shared between characters
  parties/
    <file>.yaml          a party: its members and leader (the Characters page writes these)
  places/
    <area>.yaml          the compiled room files (places compile)
    <area>.local.yaml    your own names for rooms
  gamedata/
    gamedata.sqlite      imported from silvermere's database on first start
  logs/
    server.jsonl         what the server did
    <Name>/              each bot's wire, transcript, decisions and events
```

You write `mudparty.toml`, `secrets.yaml` and the character files. The Characters page
writes the party files, and the server makes the rest.

## `mudparty.toml`

The server's config is TOML. The server reads it once at start, so restart the server
after changing it. A setting the server doesn't know is an error, not ignored, so a typo
can't pass unnoticed.

### The smallest file that works

Three things are required: the schema, where the game is, and where silvermere's
database is.

```toml
schema = 1

[game]
host = "127.0.0.1"
port = 2323

[gamedata]
silvermere_db = "E:/silvermere-data/silvermere.db"
```

Everything else has a default.

### Every setting

This file sets everything. All but the first three values are the defaults, so a line you
leave out means what it says here.

```toml
schema = 1                        # required; this mudparty reads schema 1
main_character = "Raijin"         # the character you play in MudPlay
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
vitals = "15s"                    # not used yet
room = "30s"                      # not used yet
target = "6s"                     # how old the leader's target may be and still be assisted

[logging]
file_size = "1MB"                 # roll a log file at this size
plain_files = 2                   # the live file and the one before it
zip_archives = 3                  # older files, zipped; the oldest is deleted
```

### The settings, one by one

**Top level**

| Setting | Default | Meaning |
|---|---|---|
| `schema` | required | The file format. Must be `1`. |
| `main_character` | none | The character you play yourself in MudPlay. Its card comes first on the web page and says it is played in MudPlay. Give it a character file too (with no `login`, so it never runs as a bot). |
| `logoff_timeout` | `"30s"` | When the server stops, each bot breaks off, sends `quit` and waits for the realm exit. After this long it drops the link instead. The game won't let a character quit mid-fight, so a bot that is fighting may need all of it. |

**`[game]`**: the silvermere server the bots connect to. Required.

| Setting | Meaning |
|---|---|
| `host` | Its address, such as `"127.0.0.1"` or a host name. |
| `port` | Its telnet port: silvermere's default is `2323`. |

**`[listen]`**: where mudparty listens.

| Setting | Default | Meaning |
|---|---|---|
| `client_hub` | `"127.0.0.1:7171"` | The web page, at `http://<client_hub>/`. The page has no login, so this must be a loopback address (`127.0.0.1` or `[::1]`); the server won't start otherwise. |
| `proxy` | `"127.0.0.1:2424"` | Where MudPlay connects: point MudPlay's connection here instead of at silvermere. Loopback only, like the page. |

The two must use different ports. Neither may use a port silvermere already listens on:
`2323`, `8080` and `8088` on a default silvermere.

**`[gamedata]`**: required.

| Setting | Meaning |
|---|---|
| `silvermere_db` | silvermere's SQLite database. A relative path is read from the data root. |

On first start the server imports rooms, exits, spells, classes and monsters from it into
`gamedata/gamedata.sqlite`, and reads only that copy afterwards. To import again after the
world changes, stop the server, delete `gamedata/gamedata.sqlite` and start it again.
Without game data, bots still log in but don't fight: a bot needs the game's monster names
to tell a monster from a player.

**`[stale]`**: when party information counts as too old to act on. Each is a duration.

| Setting | Default | Meaning |
|---|---|---|
| `target` | `"6s"` | A bot with `assist_leader` attacks what the leader last attacked, but only if the leader did so this recently. |
| `vitals` | `"15s"` | Not used yet. |
| `room` | `"30s"` | Not used yet. |

**`[logging]`**: how log files roll.

| Setting | Default | Meaning |
|---|---|---|
| `file_size` | `"1MB"` | A file rolls before a record would take it past this size. |
| `plain_files` | `2` | Plain files kept, the live one included. At least `1`. |
| `zip_archives` | `3` | Rolled files kept zipped after those. The oldest is deleted. |

Each log stream can override any of the three in its own table. `[logging.server]` is
the server's own log, `logs/server.jsonl`. Every bot has four streams in `logs/<Name>/`:
`[logging.wire]` (the raw bytes, both ways), `[logging.transcript]` (the game's text as a
player would read it), `[logging.decisions]` (what the bot decided and why) and
`[logging.events]` (connecting, logging in, the party, rests, switches, going
offline). For example, to keep more of the server log and less of the bulky wire capture:

```toml
schema = 1

[game]
host = "127.0.0.1"
port = 2323

[gamedata]
silvermere_db = "silvermere.db"

[logging.server]
file_size = "4MB"
zip_archives = 10

[logging.wire]
zip_archives = 1
```

**Values**

- A **duration** is a number and a unit, in quotes: `"250ms"`, `"30s"`, `"5m"` or `"1h"`.
- A **size** is `"512KB"` or `"1MB"` (powers of 1024), or a plain number of bytes.
- A **path** may use forward slashes on Windows too: `"E:/silvermere-data/silvermere.db"`.

## `secrets.yaml`

Each account's password, by account name. It is kept apart so you can share the rest of
the data root without it, and the server never writes a password to a log.

```yaml
accounts:
  Ermias: "Ermias's password"
  Kaelen: "Kaelen's password"
```

## Character files

One YAML file per character in `characters/`, named after it (`characters/Ermias.yaml`).
A file with a `login` can run as a bot. A short one:

```yaml
schema: 1
name: Ermias
class: Mage
login:
  account: Ermias
party:
  leader: Raijin
remote:
  allow: [Raijin]
combat:
  targeting:
    - assist_leader: true
    - fight_back: true
  tiers:
    - spell: mmis
      min_mp: 3
  melee: a
rest:
  start_when_any: { hp: 50%, mp: 20% }
```

The main character's file needs only a name:

```yaml
schema: 1
name: Raijin
class: Warrior
```

A caster's attack spells can be planned by level, in `combat.by_level`. The first block
whose `levels` hold the bot's level is used, and its spells are read from the top: the
first rule that applies, that MP can pay for, that has casts left and that works on the
target is cast. When none does, the bot melees (`melee`), or does nothing with `none`. As
MP comes back it climbs back up the list.

```yaml
schema: 1
name: Ermias
class: Mage
login:
  account: Ermias
combat:
  targeting:
    - assist_leader: true
  melee: a
  by_level:
    - levels: 1-7            # 3-5, 8- (8 and up), -7, or one level
      spells:
        - cast: mmis
    - levels: 8-
      spells:
        - cast: fbal         # a room spell, by the game data: cast bare
          when: { enemies: 3-, min_mp: 40% }
          max_casts: 2       # in this room, until it's clear
        - cast: lbol
          when: { min_mp: 25%, monsters: ["*shaman*"], routine: [kobold-loop] }
          max_casts: 4       # at each monster
        - cast: mmis
```

- **`when`**: every condition given must hold.
  - `min_mp`: points, or a share of the maximum; the spell's cost must be met too.
  - `enemies`: how many monsters are in the room, a range like `levels`.
  - `monsters`: case-blind globs. A single-target spell checks its target; a room spell checks anyone in the room.
  - `routine`: the routines the rule runs under, by name.
- **`max_casts`**: the bot counts each cast from the game's own lines (the spell's message, or the failed or resisted cast), never from what it sent, since a spell repeats every round by itself.
- **Room spells**: the game data says which spells go at the whole room.
- **The level**: it comes from `exp`. The bot asks for it as soon as it's in the game, and starts no fight until it knows.
- **`check`**: names any cast code the game data hasn't.
- **The older form**: `tiers` and `room_tiers` still work, read as a block for every level after these.

A block's `heals` come before its attacks, at most one heal a round:

```yaml
schema: 1
name: Ermias
class: Cleric
login:
  account: Ermias
combat:
  melee: a
  by_level:
    - levels: 10-
      heals:
        - cast: mrai         # a party spell, by the game data: cast bare
          when: { hp_below: 70%, allies: 2-, min_mp: 30% }
        - cast: mahe
          on: [self, party]  # or names: [Raijin]
          when: { hp_below: 50%, min_mp: 10 }
        - cast: mihe
          on: [self]
          when: { hp_below: 80%, enemies: 0 }   # only out of a fight
      spells:
        - cast: mmis
```

- **`on`**: whom a heal is for.
  - `self`, the default.
  - `party`: the other characters this server runs, while the room display lists them here.
  - names.
- **Who goes first**: the most hurt, by share of their maximum. A heal for the healer goes out as the bare code.
- **`hp_below`**: the target's HP line, a share or points. It's needed.
- **`min_mp`**: the healer's own MP held in reserve.
- **`allies`**: how many are below the line.
  - For a party spell, that's everyone in the party here, the healer too.
  - By default, a party spell goes when one of them is.
- **`enemies` and `routine`**: work as they do for spells.
- **Where HP comes from**: each character's own prompts, passed on by the server. So players the server doesn't run aren't healed. A share needs the maximum, which the bot's statline shows (`%H`).
- **In a fight**: a heal breaks off silvermere's auto-combat, so the bot takes its attack up again the round after.
- **Switches**: heals stop with `@auto-combat off` but not with `@auto-nuke off`.

A bot sets its own statline (the file's `statline`) so it can read its HP and MP, but
it leaves the character as it found it. Before changing anything it reads the character's
statline with `pro` and keeps it in `mudparty.sqlite`, and it puts it back when it logs off
cleanly. If the character already has the bot's statline, it sends nothing. After a crash
the saved statline stays, and goes back at the next clean logoff. `statline_restore: false`
leaves the bot's statline on. One limit: a custom statline comes back as `full custom`,
since `pro` doesn't say whether it was `custom` or `full custom`.

A bot logs in by silvermere's own dialogue. A game with a different one is written in
`login.steps`, each step waiting for some text and then sending a line, with `{account}`
and `{password}` filled in (the password from `secrets.yaml`, never logged):

```yaml
schema: 1
name: Ermias
login:
  account: Ermias
  steps:
    - { wait: "Username:", send: "{account}" }
    - { wait: "Password:", send: "{password}" }
    - { wait: "Make your selection (X to exit):", send: "M" }
    - { wait: "[MAJORMUD]:", send: "E" }
```

A step's text may come in a finished line or in a line still waiting for an answer. The
bot is in the game at the first prompt, or the room's `Obvious exits:` line, after the
last step. The game's refusals (a wrong
password, a locked account) stop the login as usual, and so does a second request for the
name or the password once it's been sent.

### A routine

A bot with a `routine:` runs a loop of its own, with no one leading it. A routine is a
file in `routines/`, shared by any character that names it: a list of rules read from the
top, where the first that applies wins and the last is what the bot does when nothing else
is due. Newhaven's arena, with its cave bear, as `routines/newhaven-arena.yaml`:

```yaml
schema: 1
name: newhaven-arena
places: newhaven             # places are looked for in this area first
params:                      # a character may change these; used as ${name}
  rest_below: 50%
  bear_hp: 80%
avoid:                       # never walked through; rooms are places, as everywhere
  rooms: [healer]
  exits: [trap]              # exit kinds, as the room files name them
do:
  - rest:                    # below the line: walk to the road and rest
      at: road
      when: { hp_below: "${rest_below}" }
      until: { hp: 100% }    # the character's rest.stop_when_all when left out
  - circuit:                 # when a lair is ready and HP allows: the bear's cavern
      lairs: [bear]          # an alias of dungeon:small-cavern-2156
      respawn: { bear: 4m }  # how long after its last kill it fills; the room file's if left out
      when: { hp_at_least: "${bear_hp}" }
  - camp:                    # otherwise: stay in the arena and fight what comes
      at: arena
      look_every: 5s         # the default
```

The rules are `rest`, `circuit`, `camp`, `gear` and `train` (below). A rule's `when` (`hp_below`,
`mp_below`, `hp_at_least`, `mp_at_least`) says when it starts; once started it runs until
it's done, unless a rule above it starts, which takes over once no fight is going on.
`road`, `arena` and `bear` are aliases in `places/newhaven.local.yaml` (see
[Places](#places)), since Newhaven has two of each.

A `circuit` visits lairs as each fills again. A lair's clock starts at its last kill, and
it's ready its `respawn` later; one not seen yet is ready now. The circuit applies when a
lair will be ready by the time the bot gets there. It takes the nearest such lair, walks to
the room next door (a lair fills when it's entered, so the bot never steps in early), goes
in when it's ready, and kills everything there. Then it plans again from where it stands,
and when no lair is ready the rules below run. A lair's clock is kept in `mudparty.sqlite`,
so it survives a restart, and a lair cut short by a rest is still ready afterwards.

- `wait: 1m` lets the bot wait next door for a lair that will be ready within a minute,
  instead of giving way to the rules below; with none ready on arrival, it waits for the
  one whose fight can start soonest.
- `pick: throughput` takes the nearest lair, counting time spent waiting as free.
- `respawn` is keyed by the lair as `lairs:` writes it (by room number, `1/2156`, for the
  long form). A lair left out takes the compiled room file's time; silvermere counts it in
  whole minutes, so a minute more may be needed.

A character names the routine, and may change its parameters:

```yaml
schema: 1
name: Ermias
login:
  account: Ermias
combat:
  targeting: [kill_order, { priority: ["*kobold*", "*rat"] }]   # a rule with no value may be a bare word
  melee: a
routine:
  use: newhaven-arena        # or just `routine: newhaven-arena`
  with: { rest_below: 60% }
gear:                        # what it carries, kept by the routine's gear rule
  - { item: club, use: wield }
  - { item: padded vest, use: wear }
  - { item: padded pants, use: wear, at: newhaven:armour-shop }   # at: a shop of your choosing
  - { item: torch, use: light }                          # lit, to see in a dark room
```

`priority: ["*"]` fights anything except a room's keeper: the shopkeepers, guards and bosses
the compiled room files name (`places compile`), which a glob never picks unless it names
one outright (#89). Without compiled room files it would attack them as it shops, and
`check` warns. A monster walking in (`A angry giant rat creeps into the room from nowhere.`) is
seen, and so is any monster the leader attacks. `fight_back` takes any monster that attacks
the bot, read from its own attack words (`The giant rat bites you for 3 damage!`) or
`moves to attack you!` (#85).

A one-off routine may be written in the character's file instead, as `routine: { do: [...] }`.

A `gear` rule (`- gear`, or `- gear: { when: {...} }`) keeps the character's `gear:`. Each
item is `wield`ed, `wear`ed, or `light`ed (a torch or a lantern, for a dark room such as
Newhaven's Small Cavern). When the routine starts and after each rest, it looks at the
inventory. An item carried but not in use is put on where the bot stands. A missing one is bought at a shop that sells it, as
the compiled room files say (those in the routine's `places` area first), and put on; then
it looks again. An item it can't get (no money, can't use it, no shop sells it, no way
there) is skipped and noted on the card, and not tried again until the bot restarts. Put
`gear` at the top of a new character's routine, so it gears up before it fights:

```yaml
schema: 1
name: newhaven-start
places: newhaven
do:
  - gear
  - train: { up_to: 3 }      # the arena takes levels 1 to 3
  - camp: { at: arena }
```

A `train` rule (`- train`, or `- train: { at: guild, up_to: 3 }`) trains a level whenever
the bot has the experience for it. The routine asks the game with `exp` and counts what's
gained after. With enough for the next level, and the next no higher than `up_to`, the bot
walks to a trainer and sends `train`. It then waits there for the new level's experience,
and trains again or goes on. Without `at:` it trains at the first of the compiled room
files' trainers for the character's `class:` (or any class), those in the routine's
`places` area first. Newhaven's Adventurer's Guild trains any class, for 5 silver a level.
If it can't pay (or the game says the experience isn't there), that's noted on the card
and tried again in 5 minutes. A trainer that won't train the bot (another class's, or a
level outside its own) gives way to the next; with none left, training stops until the bot
restarts. Put `up_to` at an arena's top level, since a level above it locks the bot out.
Once the level is known, walks keep out of level exits that won't let the bot through.

The card shows where the routine is: camping, going to rest, resting, going to a lair,
waiting for one to fill, killing, going to train, training. `@stop` (or
the page's Pause) pauses it with the rest of the bot, and `@rego` (Go on) picks it up where
it was. While it runs, the page's Go box is refused, since the routine is walking the bot.

A circuit tells the card when it's done with a lair: `cleared Small Cavern`, or `gave up on
cave bear in Small Cavern` when a monster there never fought back.

### An example: Newhaven

[`examples/newhaven`](examples/newhaven) is a whole set of files for the 1.0 goal: a new
Warrior, `Ermias`, who runs Newhaven's arena by himself. Copy its `characters`, `routines`
and `places` folders into the data root, run `places compile`, and give the account's
password in `secrets.yaml`. The bot then:

- logs in by the steps its file writes out (silvermere's own, as an example);
- buys a club, the padded set and a torch, and puts them on and lights the torch;
- trains at the Adventurer's Guild whenever it has the experience, up to level 3, since a
  fourth level locks it out of the arena;
- kills the cave bear in the Small Cavern when it's there and HP is at least 80%, through
  the arena's locked door, with the torch to see by;
- otherwise camps in the arena, fighting Newhaven's monsters by name, and below half its
  HP rests on Narrow Road and comes back.

The whole-system test `crates/mudparty-server/tests/newhaven.rs` runs these files on the
stock world. Its warrior has its creation points in strength, health and agility; one
created with none spent is too weak for the bear.

[The wiki's Character Files page](https://github.com/jyurkiw/mudparty/wiki/Character-Files)
lists every setting. The server watches `characters/`: an edited file shows on the
character's card at once, with its error if it doesn't read. A running bot takes a new
`statline` straight away. For any other change, press the card's reload button (↻, right
of its activity pill). The file is checked as `check` does, and a running bot takes it
**without logging off** once it's out of any fight, walk, rest or shopping trip (its card
says `waits for a safe point` until then). That covers combat, rest, the switches, remote,
the party (a new leader is joined) and the routine (which starts again from the top,
keeping its lair clocks). A switch you flipped by hand stays as you set it, unless the file
changed that switch. Only a changed `login` restarts the bot, logging off and on. Anything
wrong refuses the reload and shows why on the card, and the bot runs on as it was: a file
that doesn't read or has a problem, a character played in MudPlay, or a bot that couldn't
log in again (no `login`, or no password in `secrets.yaml`). `secrets.yaml` is read again
at every login, so a password added by hand needs no restart of the server.

## Party files

A party is a file in `parties/`, named after it: `Arena crew` is `parties/arena-crew.yaml`.

```yaml
schema: 1
name: Arena crew
leader: Grond          # optional: the first member leads when it's left out
members: [Grond, Braven, Tzarst]
```

- **`name`**: 1 to 30 letters, digits, spaces, `-` or `_`. Two names that make the same
  file name can't both be parties.
- **`members`**: character files, in order. A character is in one party at most: one listed
  in two stays in the first by file name.
- **`leader`**: a member. The others join its party in the game when they log in. For a
  member, this takes the place of its own file's `party.leader`. The members may send one
  another @ commands, so the leader invites them and they can ask it to wait while they
  rest, whatever their own `remote.allow` says. The leader may be the main character,
  played in MudPlay.

The server watches `parties/`, so a file edited by hand shows at once. It's the page's
file, though: the page writes it whole, and a comment in it is lost then. For a member in
play, a change takes effect at its next login, or on the card's reload button (↻).

Logging in a whole party logs in the leader first, then the others in order, a second
apart, passing over any it can't log in (the main character, one with no password).
Logging it out logs out the leader last. The Characters page does all of this (below).
The money settings ([#97](https://github.com/jyurkiw/mudparty/issues/97)) come later, in the
same file.

## Places

`mudparty-server places compile` writes `places/<area>.yaml` from the silvermere database
`mudparty.toml` names, one file per area (`--area newhaven` for one). The files list each
room's key, name, exits, spawns, lairs and shops, and scripts name rooms by them. Don't edit
them: recompiling replaces them. Your own names for rooms go in `places/<area>.local.yaml`
beside each, which recompiling never touches:

```yaml
schema: 1
area: newhaven
aliases:
  arena: 1/2150            # a key, a slug, or the game's name while it's unique
  road: narrow-road-2146
  bear: dungeon:small-cavern-2156
```

A room is named by an alias, its slug (`weapons-shop`, or `dungeon:entrance` in another
area), the game's own name while only one room has it (`Newhaven, Weapons Shop`), or its key
(`1/2141`). A name that could be several rooms is an error that lists them.

Wherever a file names a place, it may name the room by number and keep its name beside it:
`at: { room: 1/2150, name: "Newhaven, Arena" }`. The number is what's used. The name is for
you and for `check` (below), which says when the world's name for that room has changed, as
it would if the world were renumbered. Section 14 of
[the design](design/architecture.md#14-scripts-places-routes-routines-and-the-map-designed-2026-11-26)
has the rest.

## Writing the files by hand

**Schemas.** `schemas/` holds a JSON Schema for each file you write in YAML:
`character.schema.json`, `routine.schema.json`, `party.schema.json` and
`places-local.schema.json`. With them an
editor that has a YAML extension (VS Code's Red Hat YAML, for one) completes keys, shows
each setting's description, and marks mistakes as you type. Point a file to its schema with
a first line such as `# yaml-language-server: $schema=../schemas/routine.schema.json`, or
point whole folders to them in the editor's settings:

```json
"yaml.schemas": {
  "E:/Repos/mudparty/schemas/character.schema.json": "characters/*.yaml",
  "E:/Repos/mudparty/schemas/routine.schema.json": "routines/*.yaml",
  "E:/Repos/mudparty/schemas/party.schema.json": "parties/*.yaml",
  "E:/Repos/mudparty/schemas/places-local.schema.json": "places/*.local.yaml"
}
```

`mudparty-server schema --out <folder>` writes them again, from the version of mudparty you
run. A schema checks how a file is written. What it means is checked when it's read, and
against the world by `check`.

**`check`.** `mudparty-server check <file> [--level <n>] [--root <data root>]` reads a
character's, a routine's, a party's or a places local file as the server would, and prints
it with everything filled in:

- every setting, defaults too;
- a routine's parameters;
- each place as the room it names, in the long form;
- where each item of gear would be bought, in comments at the end.

A character's routine is printed inline, so what's printed is itself a file that reads the
same. Then `check` says, by file and field, what would stop the bot, and exits 1 if
anything would:

```text
routines/newhaven-arena.yaml: do[1].at: every way from Newhaven, Arena (1/2150) to Newhaven, Healer (1/2190) is barred: the shortest goes west from Newhaven, Narrow Road (1/2146) by an exit for levels 1 to 3, and the character is level 5
characters/Ermias.yaml: gear[0]: no shop selling "club" can be walked to: ...
```

It checks three things:

- **Every place can be walked to and back** from the place of the routine's last rule,
  keeping to its `avoid` and `prefer_not`. With a gear rule, so can a shop for each item.
- **Level exits.** With `--level`, a walk through a level exit that won't let the character
  through counts as no walk. Without it, the game decides on the way.
- **Rooms by number** whose names have changed.

For a party's file, it checks that the file is named after the party, that every member has
a character file, that the leader is a member, and that no member is in an earlier party
first.

`check` opens the game data as the server does, importing it from `silvermere.db` first if
`gamedata/` hasn't got it yet.

## Running

```powershell
mudparty-server --root E:/mudparty-data
```

`--root` defaults to the current folder. The server prints the web page's and the proxy's
addresses, and logs nobody in by itself: you log characters in from the page's
**Characters** page. A file's `autostart` is still read, but does nothing, and the editor
warns about it. Ctrl-C logs every character off cleanly before it exits, MudPlay's
included.

### Playing through the proxy

Point MudPlay at the proxy (`listen.proxy`, `127.0.0.1:2424` by default) instead of at
silvermere, and log in as usual. MudPlay can't tell the difference: the proxy offers the
same telnet options silvermere does and passes every byte through unchanged. The account
name you type says which character this is: the one whose file has that `login.account`,
else `main_character`. Its card on the page then follows your HP, MP and room as you play,
and its logs record the session, your password left out.

In MudPlay, a line starting with `#` is for mudparty: `#help` lists the commands, and
`#who` says which characters mudparty is playing and whether MudPlay or a bot drives each.
mudparty answers them itself, and they never reach the game. Any other `#` line goes to
the game as typed.

The character's card on the page has a command line too. What you send there goes to the
game as that character, but never into the middle of a line you're typing in MudPlay: it
waits, shown as queued, until your line has gone and its prompt has come back.

A bot whose file says `party.invite_by_injection: true` doesn't telepath `@invite` to a
leader you're playing through the proxy: mudparty types `invite <bot>` for you, the same
careful way, and the bot follows. With the leader played any other way, the bot asks by
telepath as usual.

```yaml
schema: 1
name: Ermias
login:
  account: Ermias
party:
  leader: Arandmoor
  invite_by_injection: true
```

If a bot is already playing that character, the game asks MudPlay whether to take the
character over, as it would without the proxy.

**When MudPlay disconnects** mid-game, the character stays in the game, idle: its card says
so, and it takes the page's orders like a bot. It doesn't change your statline. The server
asks the game where the character is and records that in `mudparty.sqlite`, so a downed
or nearly dead character can be found and rescued; the card shows it as "last seen". If HP
then falls below the file's `unattended.hang_up_below`, the server records where again and
hangs up. When you reconnect MudPlay and log in, the game asks to take the character over;
answer yes.

```yaml
schema: 1
name: Arandmoor
unattended:
  hang_up_below: 30%    # the default; a number of points works too, or none
```

A percentage needs the maximum HP. If your statline doesn't show it, the most HP the
session has seen stands in for it, so points are the surer choice there.

The page has two pages, linked from its top bar:
- **Characters** lists everyone with a character file, a login and a password, each with **Log in** (**Log out** while it's in play). The others are named below it, with why: the main character (it plays through MudPlay), a file with no login, or no password yet.
  - **Parties** come first, each in a box with **Log in party**, **Log out party**, **Rename** (in place: Enter saves, Escape doesn't) and **Delete** (it asks first; its members go back to the pool, and nobody is logged out). **New party** asks for a name.
  - Characters in no party are listed under **Not in a party**.
  - **Moving a character**: drag its row onto a party to put it there (out of any other), or onto **Not in a party** to take it out. Each row's **Move to…** menu does the same from a touch screen or the keyboard. The main character can be dragged from the "can't log in" line, to lead a party.
  - **The leader** is marked ★. Press another member's ☆ to make it the leader.
  - A member moved while it plays says so: `joins Grond at its next login`. Its card's ↻ applies the change now, without a logoff.
- **Status** shows the cards of the characters in play, and the main character's.
  - A bot that went offline by itself (its login failed, it was taken over, its link dropped for good) keeps its card, with the reason, until its ✕ dismisses it.
  - Logged out from the page, a bot's card goes.

On Status, each character has a card showing HP and MP, a purple XP bar with the
experience still needed for the next level (or that it's ready to train), room, and what
it's doing and against what. Its **History** button opens what the character has seen, less what the page
shows elsewhere: chat, fight lines, monsters coming and going, other text the page doesn't
read, and, greyed, the lines sent and the card's notes (in the game, resting, the party).
Room displays, the sheets, `par`, and the output of commands such as `look`, `help`,
`list` and `who` are left out. Each kind can be hidden; the last 500 lines are kept, until
the server stops. A bot's card has a reload button (see
[Character files](#character-files)) and a red ✕ that logs it out, by its activity pill, then Wait and Ok, the
combat, nuke, rest and all switches, a kill box, a command line to the game, and a "Go"
box that walks the bot to a room: a key like `1/2141`, or a place from the compiled room
files (`weapons-shop`; see [Places](#places)). The bot plans its route from the game data,
confirms each room as it goes, opens doors and bashes locked ones, plans round an exit the
game refuses, and waits out a fight on the way.

Each card's **Sheet** button opens the character's sheet, with its level, charm and money
on the card beside it. The **Stats** tab is the game's `st`, laid out and coloured as the
game prints it. Each label, and the race and class, is a link to the game's own `help` for
it, asked of that character (or anyone in the game) and shown in a window over the sheet.

The **Inventory** tab lists the coins (what they're worth, the weight, how many more fit),
then what's worn and held, as `look` shows it, then what's carried. Each item's name opens
`look <item>`. Worn items can be removed. Carried ones can be equipped, dropped, given to
another character, and sold when the character is in a shop that buys. **Look** shows
`look <name>`.

A bot reads both tabs after logging in, and **Refresh** reads them again once it isn't
fighting or resting; an item action refreshes them after it. They also fill whenever the
output comes, as from `@do st`. For a character you play in MudPlay, help, looks and item
actions are typed into your session, and the sheet fills when you type `st` or `i`. The
sheet is kept while the character is offline, until the server stops.

In the game, a player on a bot's `remote.allow` list can command it by telepath or
gangpath: `/Ermias @help` lists the commands.

## Testing

```powershell
cargo test --workspace
```

The whole-system tests run a real silvermere in-process from its stock world. The first
build takes a while, because it builds silvermere too.

## License

MIT
