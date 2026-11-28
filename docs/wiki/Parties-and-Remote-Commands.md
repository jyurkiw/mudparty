## Joining a party

```yaml
party:
  leader: Raijin               # whose party to join after login
  invite_by_injection: false   # the default
  role: member                 # the default; leader joins no one
```

| Setting | Default | Meaning |
|---|---|---|
| `leader` | none | The leader to follow. With none, the bot joins no party. |
| `invite_by_injection` | `false` | When the leader is the character you play through mudparty's proxy, have mudparty type `invite <bot>` for you instead of the bot asking by telepath. See [Playing Through MudPlay](Playing-Through-MudPlay#invites-typed-for-you). |
| `role` | `member` | `leader` for a character that leads: it joins no one, whatever `leader` says. |

## Party files

> **Coming with [#131](https://github.com/jyurkiw/mudparty/issues/131)–[#133](https://github.com/jyurkiw/mudparty/issues/133)** (open pull requests): the Characters page, the card's ✕, party files, and no automatic logins. Until they merge, each card has **Start** and **Stop**, and `autostart: true` starts a bot with the server.

A party can also be a file in `parties/`, named after it: `Arena crew` is `parties/arena-crew.yaml`. The Characters page writes these; one written by hand reads the same.

```yaml
schema: 1
name: Arena crew
leader: Grond          # optional: the first member leads when it's left out
members: [Grond, Braven, Tzarst]
```

| Setting | Default | Meaning |
|---|---|---|
| `schema` | required | Must be `1`. |
| `name` | required | 1 to 30 letters, digits, spaces, `-` or `_`. The file is named after it, in lower case with spaces as `-`; two names that make the same file can't both be parties. |
| `members` | none | Character names, in order. A character is in one party at most: one listed in two stays in the first by file name. A name with no character file is kept, and shown greyed. |
| `leader` | the first member | A member. The others join its party in the game when they log in. |

- **For a member, the party file's leader takes the place of its own `party.leader`**, and a member that leads joins no one. A character in no party file goes by its own `party` settings.
- **The members may send one another @ commands**, as if each were on the others' `remote.allow`: a bot invites only those it allows, so without this the leader would never invite its members, and they couldn't ask it to wait while they rest.
- **The leader may be your main character**, played in MudPlay.
- **A change takes effect at a member's next login**, or on its card's ↻. The game party isn't touched while it plays.
- **The server watches `parties/`**, so a file edited by hand shows at once. The page writes a file whole, so a comment in it is lost then.
- **`check`** reads a party file too: see [Checking Your Files](Checking-Your-Files).
- The money settings ([#97](https://github.com/jyurkiw/mudparty/issues/97)) come later, in the same file.

**How a bot joins**, once it's in the game:

1. It sends `set follow normal`, so it sees full room descriptions while it's dragged along.
2. It checks `par`. If it's already following the leader, it's done.
3. Otherwise it telepaths `@invite` to the leader. MudPlay invites a member it permits, the way it does for a MegaMud bot; or invite it yourself with `invite <bot>`.
4. When the invitation comes, it sends `follow <leader>`, and it's in.

- **It must be in the leader's room.** Inviting and following both need it. A bot that isn't with its leader says `not with leader` on its card, and checks `par` again every 30 s.
- An `@invite` that goes unanswered is asked again after 30 s.
- **Losing the party** (the leader leaves, the bot is removed, or it sees `You are no longer following <leader>.`) starts the join again.
- `@join <leader>` from an allowed player starts a join with that leader.

From then on the game moves the bot with the leader. The card shows the party state: joining, waiting for an invitation, following, or not with the leader.

## @ commands

Players on a bot's `remote.allow` list can command it from the game, by telepath or gangpath, MegaMud-style:

```
/Ermias @health
bg @stop
```

```yaml
remote:
  allow: [Raijin, Kaelen]          # who may send @ commands
  channels: [telepath, gangpath]   # the default
  warn_denied: false               # the default
```

| Setting | Default | Meaning |
|---|---|---|
| `allow` | nobody | The players whose @ commands it takes. |
| `channels` | `[telepath, gangpath]` | Where it listens: `telepath`, `gangpath`, or both. |
| `warn_denied` | `false` | Answer a refused command with the MegaMud failure reply. Off, a refusal is silent. |

- **A command** is a message starting with `@` from someone on `allow`. The first word is the command, case-blind, less one trailing `!`. An `@word` that isn't a command is chat and gets nothing.
- **Replies** go back on the same channel: a telepath as `/<sender> <reply>`, a gangpath as `bg <reply>`. They're shaped as MudPlay's, in `{…}`, because MudPlay reads some of them back.
- **Hard blocks** are refused silently whatever `warn_denied` says: anything with `reroll` in it, and `@do` with `suicide`.
- The web page's buttons go through the same handlers, so a page order and an @ command do the same thing.

### The commands

| Command | Does | Replies |
|---|---|---|
| `@help [command]` | Lists the commands, or one command's syntax. Long lists come in parts. | the list |
| `@health` | HP and MP, and whether resting or meditating. | `{HP=43/43,MA=15/34, Resting}` (no MA part for a class without mana) |
| `@status` | What it's doing, where it is, and ailments. | `{idle; Arena Practice Room; no ailments}`; or `fighting`, `resting`, `meditating`, and `ailments: poisoned` |
| `@where` | Its room, from `/room` and the game data, and the room's visible exits. | `{Arena Practice Room (map 1, room 206); exits: north, up}` |
| `@exp` | Experience made this session, needed for the next level, the rate and the time to level. | `{Made: 1,500  Needed: 1,304 (L2)  Rate: 652/hr  Will level in: 2h 0m}` |
| `@version` | mudparty's version. | `{mudparty 0.1.0}` |
| `@auto-all [on\|off]` | Every engine off, or back on as they were. A bare command flips it. | `{@auto-all: off}` |
| `@auto-combat [on\|off]` | Combat on or off. | `{@auto-combat: on}` |
| `@auto-nuke [on\|off]` | Attack spells on or off (off is melee only). | `{@auto-nuke: on}` |
| `@auto-rest [on\|off]` | Resting by itself on or off. | `{@auto-rest: on}` |
| `@stop` | Pauses movement and automation, and a routine, until `@rego`. Doesn't log off. | `{movement paused}` or `{already @stopped}` |
| `@rego` | Goes on after `@stop`. | `{resuming}` or `{nothing to resume}` |
| `@do <command>` | Sends the command to the game as typed. | `{ok}` |
| `@kill <monster>` | Makes that monster the target until it dies (the `kill_order` rule). | nothing |
| `@wait` | A hold: no new fight is picked, though one going on goes on. | nothing |
| `@ok` | Ends a `@wait` hold. | nothing |
| `@invite` | The bot invites the sender into its party. | nothing; refused with `{I'm following <leader>; denied.}` while it follows someone |
| `@join [leader]` | The bot joins the sender's party, or the named leader's. | nothing; refused the same way, unless it's from the leader already followed |

- A switch you set stays set across reconnects, until the bot is stopped.
- `@where`, `@status` and `@exp` ask the game first (`/room`, or `exp`). One question serves every query waiting on it, and after 5 s with no answer the reply says what's known (`Location unknown`).
- `@health` before the first prompt is refused with `HP unknown - no prompt observed yet`.
- A character can receive only about four telepaths every 3 s, so a bot answers quickly typed commands a little at a time; a telepath that wasn't sent is tried again, up to 3 times.
