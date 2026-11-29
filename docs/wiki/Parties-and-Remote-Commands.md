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
- **A change takes effect at a member's next login**, or on its card's ↻, which applies it without a logoff: the bot joins its new leader. A member taken out of a party stops following, but stays in the game party until it logs off.
- **The server watches `parties/`**, so a file edited by hand shows at once. The page writes a file whole, so a comment in it is lost then.
- **`check`** reads a party file too: see [Checking Your Files](Checking-Your-Files).

### The party's money

A party's file can say who holds its money. Shop prices go by the buyer's charm (buying costs `(110 − charm/5)%` of the list price, and selling pays `(charm/2 + 25)%`), so one member, the **banker**, holds the money, banks it and shops for everyone.

```yaml
money:
  banker: highest_charm     # or a member's name
  keep: 0                   # what each other member keeps
  banker_keeps: 5 gold      # what the banker carries after a bank run
  bank_at: newhaven-bank    # optional: the bank to use
```

| Setting | Default | Meaning |
|---|---|---|
| `banker` | `highest_charm` | A member's name, or `highest_charm`: the member whose sheet shows the most charm, ties going to the first listed. A member whose sheet hasn't been read yet isn't counted. |
| `keep` | `0` | What each other member holds back; `0` gives everything to the banker. |
| `banker_keeps` | `0` | What the banker carries out of a bank, to shop with. |
| `bank_at` | any bank | The bank to use, a place. |

Money is written as coins (`5 gold`, `120 silver`, `2 platinum 50 gold`; runic, platinum, gold, silver, copper) or a bare number of copper. A runic is 100 platinum, a platinum 100 gold, a gold 10 silver, and a silver 10 copper.

The party's box on the Characters page shows its **money panel**:
- the banker, and why it's the one (`named in the party file`, or `the most charm, 75`);
- the keep settings;
- each member's coins, weight, how many more coins it can carry, and charm, from its sheet;
- a warning when the banker is full.

A named banker who isn't a member is a problem, shown on the party and by `check`.

**Picking up coins.** A bot picks up the coins it sees on the floor where it stands, a `get silver` for each kind (the game gives it as many as it can carry), once all is calm. When its party's banker is in the room, it leaves them to the banker. A bot in no party picks up its own.

**Giving to the banker.** Each other member gives its coins above `keep` to the banker by itself, whenever they share a room and all is calm: no fight, no rest (a give ends one), and no walk or routine errand under way. It gives the highest coin first, `give 3 gold to Ermias`, at most 32,767 of a coin at a time (the game's limit). A member holding coins that hasn't seen the banker presses Enter now and then to see who's in the room. Each give shows on the member's card (`gave Ermias 40 silver`), and the inventory is read again after it.

The game gives only what the banker can carry (three coins weigh 1). When it takes nothing, the banker is full: the members stop and hold the rest, and the money panel says so, until a bank run gives it room. A banker that refuses coins (`Ermias refuses your offer.`) stops the giving until the party file changes or the banker logs on again. A banker that isn't running is given nothing.

The page can also send money the other way, for a training fee say: the **give money** order, `25 silver` to a member in the same room.

**Bank runs.** When the banker is in a bank (a room whose file says `shop: { type: bank }`; run `places compile` for them), it puts the party's money in:

1. It deposits everything above `banker_keeps` (`deposit <copper>`, nine digits at most). The game changes its purse up into the fewest coins.
2. Its purse is lighter, so its sheet shows room, and the members there give it their coins (above).
3. Once the giving has been quiet for 5 seconds it deposits again, and so on until a round brings nothing in. A party can hold more coins than one character can carry, so a run often takes several deposits.
4. `bankbook`: the panel shows what's **on deposit**.

A run starts by itself when the banker comes into a bank holding more than `banker_keeps`, or while a member holds more than `keep`. It also starts from the panel's **Bank run** button, or `@bank` from an allowed player. Each deposit shows on the banker's card, and the run ends with `bank run done: 2 deposits, 120000 copper on deposit`. A banker played in MudPlay doesn't bank by itself, or on the button, yet. A member not in the bank room keeps its coins until the next run.

**Shopping.** Prices go by the buyer's charm, so the banker buys the party's gear. A member **wants** an item of its `gear:` that its inventory sheet doesn't show. When the banker is in a shop that sells something wanted (by the compiled room files):

1. It sends `list`, and reads each item's price at its own charm.
2. It buys each wanted item the shop sells, cheapest first. When it can't afford one, its card says so, with the price, and it stops there: nothing dearer is affordable either.
3. It gives each item to its owner (`give club to Kaelen`) if the owner is in the room. Otherwise it **holds** the item, shown on the money panel, presses Enter now and then to see who's there, and gives it when they meet. An owner that can't carry it leaves it held.
4. The owner puts it on as its `gear:` says (`wield`, `wear` or `light`), and its sheet is read again.

Shopping starts by itself when the banker comes into such a shop, or when a member's sheet shows a want while the banker is in one. It also starts from the panel's **Shop** button, or `@shop`. Nothing is bought twice on one visit. A banker played in MudPlay doesn't shop by itself, or on the button, yet. A routine's own `gear` rule still buys for itself, at its own charm. **Selling.** The **sell** order on an item a member carries has the member give it to the banker. The banker has to be in the same room, or the order is refused. The banker sells it at its own price in the first shop that buys it, and a shop buys what it sells. A shop's sales come before its buying, so the money is there. The banker's own items go straight on its list. The money panel shows what's **to sell**, and each sale (`sold club for 23 copper`) or refusal shows on the banker's card. The order comes from the server's feed, and the sheet's item actions ([#101](https://github.com/jyurkiw/mudparty/issues/101)) will put a button on it.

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
| `@bank` | If the bot is its party's banker and stands in a bank, a bank run, as the panel's button. | nothing; ignored by any other member |
| `@shop` | If the bot is its party's banker and stands in a shop, it buys the members' gear there, as the panel's **Shop** button. | nothing; ignored by any other member |

- A switch you set stays set across reconnects, until the bot is stopped.
- `@where`, `@status` and `@exp` ask the game first (`/room`, or `exp`). One question serves every query waiting on it, and after 5 s with no answer the reply says what's known (`Location unknown`).
- `@health` before the first prompt is refused with `HP unknown - no prompt observed yet`.
- A character can receive only about four telepaths every 3 s, so a bot answers quickly typed commands a little at a time; a telepath that wasn't sent is tried again, up to 3 times.
