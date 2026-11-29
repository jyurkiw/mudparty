## The commands

```text
mudparty-server [--root <data root>]
mudparty-server places compile [--area <name>] [--root <data root>]
mudparty-server check <file> [--level <n>] [--root <data root>]
mudparty-server schema [--out <folder>] [--root <data root>]
```

| Command | Does |
|---|---|
| `mudparty-server` | Runs the server on the data root (default: the current folder) until Ctrl-C. |
| `places compile` | Writes the compiled room files into `places/`. See [Places](Places). |
| `check <file>` | Prints a file as the server reads it, and what would stop it. See [Checking Your Files](Checking-Your-Files). |
| `schema` | Writes the JSON Schemas. See [Checking Your Files](Checking-Your-Files). |
| `--help` | Lists these. |

## Starting

```powershell
mudparty-server --root E:/mudparty-data
```

On start the server:

1. reads `mudparty.toml` and `secrets.yaml`;
2. imports the game data from `silvermere.db` into `gamedata/`, the first time;
3. reads every file in `characters/` and `parties/`, and watches both folders for changes;
4. logs nobody in: you log characters in from the page's **Characters** page (a file's `autostart` is still read, but does nothing);
5. serves the web page on `listen.client_hub` and the MudPlay proxy on `listen.proxy`, and prints both addresses.

## Stopping

Ctrl-C logs every character off cleanly before the server exits: each bot breaks off what it's doing, puts its character's statline back, sends `quit` and waits for the realm exit, for up to `logoff_timeout` (30 s). A character played through the proxy is logged off too. The server prints how each one ended.

## The web page

Open `http://127.0.0.1:7171/` (or your `listen.client_hub`). Its top bar links two pages, **Status** (`/#status`, the cards) and **Characters** (`/#characters`); the browser's back and forward buttons move between them.

### Characters

The characters you can log in: those with a character file, a `login` and a password in `secrets.yaml`. The others are named on a line at the bottom, with why: your main character (it plays through MudPlay), a file with no `login`, or no password yet.

Each row shows the name, class, level (as its sheet last said) and what it's doing, with **Log in**, or **Log out** while it's in play, and a **Move to…** menu.

- **Parties** come first, each in a box, with its members in order and the leader marked ★. Press another member's ☆ to make it the leader.
  - **Log in party** logs in every member not in play: the leader first, then the others a second apart, so they find it in the game to join. It passes over any it can't log in, and says who.
  - **Log out party** logs out every member the server runs, the leader last.
  - **Rename** edits the name in place: Enter saves, Escape leaves it.
  - **Delete** asks first. Its members go back to the pool, and nobody is logged out.
  - A party's problems show in its box: a member with no character file (greyed), a leader who isn't a member, a member who's in another party first.
- **New party** asks for a name.
- **Not in a party** lists the rest.
- **Moving a character**: drag its row onto a party (it leaves any other), or onto **Not in a party** to take it out. **Move to…** does the same from a touch screen or the keyboard. Your main character can be dragged from the bottom line, to lead a party.
- **A member moved while it plays** takes the change at its next login, and its row says so (`joins Grond at its next login`). Its card's ↻ applies the change now, without a logoff.

Every change is written to the party's file at once. See [Parties](Parties-and-Remote-Commands#party-files).

### Status

The cards of the characters in play, your main character first:

- every character with a session: logging in, in the game, reconnecting or logging off;
- your main character, always;
- a bot that went offline by itself (its login failed, it was taken over, its link dropped for good), with the reason, until its ✕ dismisses it. A bot you log out leaves at once.

With nobody in play, Status says so and links to Characters.

**Each card shows:** the name and class; HP and MP bars, and a purple XP bar with the experience still needed for the next level (or that it's ready to train); the room (map, room and name); what it's doing (`offline`, `connecting`, `logging_in`, `reconnecting`, `logging_off`, or in the game `fighting`, `resting`, `meditating`, `waiting` or `idle`; resting and meditating come from the prompt, so a `rest` typed by hand shows too); its target and the attack on it (a cast code or `melee`); the switches and who holds it; its party state; the routine's part and notes; a walk under way; why it last went offline; and a file error. Its **Sheet** and **History** buttons open windows (below).

**A bot's card has:**

| Control | Does |
|---|---|
| **↻** (right of the activity pill) | Reads its file again. See [reloading a file](#reloading-a-file). |
| **Edit** | Opens its file in the editor. See [editing a file](#editing-a-file). |
| red **✕** (right of ↻) | Logs it out; on a card kept after it went offline by itself, takes the card off Status. A character played in MudPlay has none: log it out there. |
| **Wait** / **Ok** | A hold, as `@wait` and `@ok` (held by `web`). |
| **Pause** / **Go on** | Pauses movement, automation and the routine, as `@stop`; and goes on, as `@rego`. |
| combat, nuke, rest, all | The switches, as `@auto-combat`, `@auto-nuke`, `@auto-rest` and `@auto-all`. |
| **Kill** box | Attack this monster first, until it dies, as `@kill`. |
| **Go** box | Walk to a place. See [Walking](Walking). |
| **Send** box | A line for the game, as that character. |

### Reloading a file

The server watches `characters/`: an edited file shows on its card at once, with its error if it doesn't read, and a running bot takes a new `statline` straight away. For any other change, press the card's **↻**. The file is checked as `check` does, and a running bot takes it **without logging off**, at its next safe point: out of any fight, walk, rest, and gear or training errand. Until then its card says `config … waits for a safe point`; once it has, `config …`.

| What changed | What happens |
|---|---|
| `combat` | The new targeting, spells and melee, from the next round. What the bot knew of the room, its level and its kill order stay. |
| `rest` | The new thresholds and command. |
| `automation` | A switch changes only if the file changed it. One you flipped from the page or with an @ command stays as you set it. |
| `remote` | The new allow list and channels, at once. |
| `party` (or its party file) | A new leader is joined: the bot checks `par`, and asks to be invited. Without a leader, it stops following, but stays in the game party until it logs off. |
| `routine`, `gear` | The routine starts again from the top. Lair clocks, trainers that refused it, and a pause stay. Gear it skipped is tried again. |
| `statline` | Set at once, as when the file is saved. |
| `login` | Needs a new session: the bot logs off and on. |

After taking a change, the bot presses Enter to see the room again, so the new settings act at once.

Anything wrong refuses the reload, says why on the card, and leaves a running bot as it was: a file that doesn't read or has a problem, a character played in MudPlay, or a bot that couldn't log in again (no `login`, or no password). `secrets.yaml` is read again at every login, so a password added by hand needs no restart of the server.

### Editing a file

**Edit**, on a card or on a row of the Characters page, opens the character's file in a modal. Characters that can't log in yet have an Edit button too, so you can fix a file that doesn't read.

**The form tabs** edit the file a part at a time, with pickers from the game data and your files:

| Tab | What it edits |
|---|---|
| **Character** | the class (from the game's classes), `autostart` |
| **Login** | the account, its password (written to `secrets.yaml` and never shown again; the tab says only whether one is set), `takeover`; or adds or removes the login |
| **Combat** | the targeting rules in order (move them with ↑ ↓; `priority` names are offered from the game's monsters as you type), melee, spell tiers and room tiers (from the spells the class can cast, with their mana), the switches |
| **Rest** | when to start (HP or MP below, `40%` or points) and stop (both at), `rest` or `meditate`, telling the leader |
| **Party** | the leader, invite by injection, the role; who may send @ commands, the channels, answering refusals |
| **Gear** | each item (offered from the shops), wield, wear or light, and the shop to buy it at |
| **Routine** | none, or a routine from `routines/`, with its parameters (each shows the routine's default; fill one in to change it) |

A form's problems and findings show at the setting they concern. A form save **rewrites the file** from what the server reads, every setting written out, defaults too: a file with comments says so when it opens, and asks before the save. Settings with no form yet (`statline`, written `login.steps`, `stealth_opener`, `unattended`, a routine written in the file) are named at the top of the form, and kept as they are; so are level blocks (`by_level`), which the Combat tab notes.

Moving to the **YAML tab** shows the forms' changes as YAML, and moving back reads the text into the forms; text that doesn't read keeps you on the YAML tab, saying why. The YAML tab is the whole file as text:

- **Checked as you type.** A moment after you stop typing, the server reads the file as it would and runs `check` on it. Problems (the file doesn't read, a place no walk reaches, an item no shop sells) are listed under the text, each at its setting, and block the save. The validator's findings (errors, warnings and notes, as [Checking Your Files](Checking-Your-Files#traps-findings-by-level) lists them) show too, but don't block it.
- **Saved as typed**, comments and all, with **Save** or Ctrl+S. Tab puts in two spaces. The card shows the new file at once; a running bot takes it on its card's ↻.
- **Changed on disk meanwhile.** If the file changed since you opened it, the save is refused and both versions are shown side by side: **Load theirs** drops what you typed, and **Keep mine** saves over the file as it is now.
- Closing with unsaved changes asks first.

**New character**, in the page's header, makes a new file: the character's name (letters only, and it must already exist in the game: mudparty doesn't create characters), a class, the account (the name, if left empty) and its password (written to `secrets.yaml`). Characters in silvermere's database with no file yet are listed, and picking one fills its class; that list is only as fresh as silvermere's last save. **Create** writes `characters/<name>.yaml`, never `.yml`, and the editor opens on it. Its card appears at once, ready to log in.

### The sheet

Each card's **Sheet** button (with the level, charm and money beside it) opens the character's sheet. A bot reads it after logging in (`st`, `i`, `exp` and `spells`); **Refresh** reads it again once the bot isn't fighting or resting. A character you play in MudPlay has nothing typed for it at login. Its sheet fills from the commands you type yourself (`st`, `i`, `spells`), and its **Refresh** types them into your session, waiting for any half-typed line. What each sheet last showed is kept in `mudparty.sqlite`. So after a restart, a card shows its sheet before the character logs in, and a party's banker is picked by the charm it last showed.

- **Stats** is the game's `st`, as the game lays it out. Each label, and the race and class, opens the game's own `help` for it.
- **Inventory** lists the coins (worth, weight, room for more), what's equipped (each with **Remove**; **Look** shows `look <name>`), and what's carried, each with **Equip**, **Drop**, **Give** to another character, and **Sell**. In a party with a banker, Sell gives the item to the banker, who sells it at its own price in the next shop that buys it ([Parties](Parties-and-Remote-Commands)). Without a banker, Sell is offered only in a shop that buys, and sells there. An item's name opens `look <item>`. Each action is checked against the sheet first, so an item the sheet doesn't show is refused. It's then sent through the bot's pacing, and the sheet is read again afterwards, along with the sheet of anyone given the item. For a character played in MudPlay, the line is typed into your session, and the sheet fills when you type `i`.
- **Spells** lists the spells (or kai powers) the character knows, as `spells` prints them: the level each is learnt at, its mana cost, its cast code and its name. A name opens the game's `help` for it. A bot reads the list once after logging in, and again on Refresh.

For a character you play in MudPlay, help, looks and actions are typed into your session, and the sheet fills when you type `st` or `i`.

### Map

**Map** in the top bar draws the rooms around a character, as MudPlay's map does, in the browser. It needs the compiled room files (`places compile`) for shops and lairs, and the game data for the rooms.

- **Follow** picks the character whose room is the middle. The map follows it as it walks, and asks the server for the rooms further on as it nears the edge. Dragging or zooming stops the following (the note says *browsing*), and **Center on player** takes it back.
- Each room is a square, and its exits are lines to the rooms they lead to. Dashed lines are doors, gates and other special exits. A short yellow line is an exit to a room that doesn't fit where the grid wants it (MajorMUD's map doesn't always come back on itself). A dotted curve is an exit to a room drawn somewhere other than the next square over.
- **Up and down** are ▲ and ▼ on a room, not lines. The rooms a level above or below are drawn faintly, and **Level** ▲ ▼ shows another level.
- **Overlays**, each turned on and off from the **Overlays** menu and explained in the **Legend**:
  - shops are blue, banks gold and trainers purple;
  - lairs have a red edge, with the time until each fills again (`1:13`, or `ready`) once a bot has cleared it;
  - a white corner means a named monster stands in the room: a shopkeeper, a guard or a boss;
  - a red cross is a room a running bot's routine keeps out of;
  - each running bot's circuit is numbered in its colour (`1`, `2`, …), with `c` where it camps and `z` where it rests;
  - orange exits are level gates, and violet ones lead to another map.
- Hovering over a room shows its name, its key (`1/2150`), its exits and their kinds, its shop, its lair, who stands there, and its room spell.
- **Characters** in the game are coloured circles with their initial. A walking character's route, the rooms it still has to go through, is a line in its colour.
- Drag to pan, and use the mouse wheel to zoom about the pointer. Zoomed in far enough, the rooms are named.
- **Clicking a room** opens its details beside the map: its key and area, each exit with the room it leads to and its kind, its shop and what it sells (or the class it trains), its lair's monsters and respawn, and its room spell.
- **Find a room** searches every room in the game by name, or takes a key (`1/2150`). Choosing a match shows that room's level, centres the map on it and opens its details. **Center on player** goes back to following.
- **Right-click a room** for its menu:
  - **Walk *name* here**: the followed character walks there. **Run *name* here** does the same with combat off for the walk, turned back on when it arrives.
  - **Set as destination**: the bar shows the destination and how many steps it is, and the map draws the way as a dashed line. **Go** walks it, **Run** runs it, and **✕** clears it.
  - **Center on this room**, and **Details**.
  - **Save as Go To…**: asks for a name, then adds it to the area's local places file (`places/<area>.local.yaml`) as an alias, for walks and routines.
  - **Avoid this room** (or **Stop avoiding this room**): adds it to the local file's `avoid:` list, which every walk keeps out of. The room is crossed out.
- **Go to…** lists the saved places and your recent destinations. Choosing one sets it as the destination.
- **Build a routine** opens a panel for making a routine on the map:
  - Click rooms to add them as a [loop](Routines#loop)'s waypoints, in order. The map draws each leg as it would be walked, numbered `W1`, `W2`, …
  - In the panel, give each waypoint a command, a wait and *no rest*, and move or remove it with ↑ ↓ ✕.
  - Right-click a room to **Add to the circuit (a lair)**, which goes in a circuit above the loop (`L`), or to **Rest here** below an HP share you set (`R`), which goes above both.
  - **Save as a routine** writes `routines/<name>.yaml`, with every room named in full (`newhaven:weapons-shop`), and asks before writing over a routine of the same name. Name it as a character's `routine:` to run it. The file is yours to edit by hand afterwards.

The page asks for `GET /map?from=1/2150&radius=12` (the rooms laid out on a grid), `GET /rooms?q=cavern` (a search) and `GET /room?key=1/2156` (one room's details) `GET /overlays` (lair clocks, each running bot's circuit, camp, rest and avoided rooms, and the local files' avoided rooms), `GET /route?from=&to=` (a walk's rooms) and `GET /places` (the saved names), all as JSON, and takes `POST /place` to save or avoid a room and `POST /routine` to save a routine built on the map, which other tools can use too.

### History

Each card's **History** button opens what the character has seen, less what the page shows elsewhere: chat, fight lines, monsters coming and going, and other text, with the lines sent and the card's notes greyed. Room displays, the sheets, `par`, and the output of commands such as `look`, `help`, `list` and `who` are left out. Each kind can be hidden. The last 500 lines are kept, until the server stops.

### Your main character

Your main character's card has the command line too: a line sent there goes into your MudPlay session, but never into the middle of a line you're typing; it waits, shown as queued, until your line has gone and its prompt has come back.

The page has no login, which is why it listens on loopback only.

## The server's own record

`mudparty.sqlite` in the data root is the server's:

- each character's own statline, while a bot's is set (see [Accounts and Login](Accounts-and-Login#the-statline));
- when each lair was last cleared, for circuits (see [Routines](Routines#circuit));
- where a character was last seen, for one left in the game when MudPlay dropped (see [Playing Through MudPlay](Playing-Through-MudPlay#when-mudplay-drops)).

Leave it be; delete it only to forget all three.
