A bot can walk to a room by itself: from the web page's **Go** box, or because its [routine](Routines) sends it.

## The Go box

Each bot's card has a **Go** box. Type a place (a key like `1/2141`, a slug like `weapons-shop`, or an alias; see [Places](Places#naming-a-room)) and press **Go**. The card shows the walk step by step, and says why if it fails. While a routine runs, the Go box is refused (`the routine is walking the bot: @stop it first`): pause the bot first.

## Routes

Routes come from the game data: the shortest walk over the exits a bot can pass by walking.

- **Walked:** plain exits, doors and gates, map changes, level exits (the game refuses a character outside the range), and the kinds silvermere passes like plain ones (`ticket`, `user_count`, `block_guard`, `delay`).
- **Not walked:** key, spell, item, toll, action, hidden, trap, text, remote, class, race, timed and alignment exits.

Ties go to the exit found first, in direction order, so a world and its rules always give the same walk.

## How a walk goes

1. The bot asks `/room` to find where it is, plans, and sends one direction at a time.
2. After each step it waits for the room display, then confirms the room with `/room`. A wrong room makes it plan again from there; after three, it gives up.
3. `There is no exit in that direction!` sends it back to finding where it is.
4. **Doors:** a closed door gets `open <dir>`, and a locked one `bash <dir>`, up to 8 tries. A bash is a strength roll, and can hurt a little. (Newhaven's arena door to the cave bear is locked.)
5. **An exit the game refuses** (a level, alignment or timed exit, one needing a spell or item) is marked refused for the walk, and it plans round it, up to three times, before ending with the game's words.
6. **A fight pauses it.** Once the fight is over, it finds where it is and goes on.
7. A line with no answer for 10 s is asked again, three times; then the walk ends (`the game gave no answer`).
8. **Mortally wounded** (HP at 0 or below), silvermere refuses every move, and the walk ends saying the bot can't move until it heals.

Once the bot knows its level (from `exp`, or a training), walks keep out of level exits that won't let it through.

## Avoiding rooms and exits

A routine's `avoid` and `prefer_not` shape every walk it makes:

```yaml
avoid:
  rooms: [healer]          # never walked through: places
  areas: [ancient-crypt]   # never walked through: compiled areas
  exits: [trap, toll]      # exit kinds never used
prefer_not:
  "dungeon:entrance": 20   # allowed, but counted as 20 steps more
```

| Setting | Meaning |
|---|---|
| `avoid.rooms` | Places the walk never passes through. |
| `avoid.areas` | Whole areas, by their compiled names. |
| `avoid.exits` | Exit kinds, as the room files name them: `normal`, `spell`, `key`, `item`, `toll`, `action`, `hidden`, `door`, `map_change`, `trap`, `text`, `gate`, `remote_action`, `class`, `race`, `level`, `timed`, `ticket`, `user_count`, `block_guard`, `alignment`, `delay`, `cast`, `ability`, `spell_trap`. |
| `prefer_not` | Rooms by place, each with how many extra steps it counts as. The walk goes through only when the way round is longer than that. |

When no walk is left, the error says what's in the way: the router plans once more without the rules and names the first thing on that walk.

```text
every way from Newhaven, Arena (1/2150) to Newhaven, Weapons Shop (1/2141) is barred: the shortest goes through Newhaven, Narrow Path (1/2143), which is avoided
```

`mudparty-server check` proves, before the bot runs, that every place a routine names can be walked to keeping to these rules. See [Checking Your Files](Checking-Your-Files).

## Not built yet

- The room isn't tracked between walks: after a party drag or a flee, the last known room is stale until the next `/room` ([#62](https://github.com/jyurkiw/mudparty/issues/62)).
- Picking locks, for thieves.
- Walking paths and loops ([#18](https://github.com/jyurkiw/mudparty/issues/18)).
