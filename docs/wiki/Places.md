Scripts name rooms as *places*. The rooms come from the game's own database, compiled into readable files, and you give rooms names of your own beside them.

## Compiling the room files

```powershell
mudparty-server places compile --root E:/mudparty-data
mudparty-server places compile --area newhaven --root E:/mudparty-data
```

This reads the `silvermere.db` that `mudparty.toml` names (read-only) and writes one file per area into `places/`: `places/newhaven.yaml`, `places/dungeon.yaml`, and so on (316 areas for the stock world). `--area` writes one. Run it again after the world changes. **Don't edit these files**: recompiling replaces them.

What a compiled file holds, trimmed from the stock world's `places/newhaven.yaml`:

```yaml
schema: 1
area: newhaven
rooms:
  adventurers-guild:
    key: 1/2147
    name: Newhaven, Adventurer's Guild
    type: shop
    exits:
      south: narrow-road-2146
    boss: Corwyn
    shop: { name: Training Room, type: training, trains: any class }
  arena-2150:
    key: 1/2150
    name: Newhaven, Arena
    type: arena
    levels: 1-3
    exits:
      north: { to: dungeon:entrance, kind: door, lock: locked, bash: 30 }
      up: narrow-road-2146
    spawns:
      monsters: [giant rat, lashworm, filthbug, carrion beast, acid slime, kobold thief]
      max: 2
  weapons-shop:
    key: 1/2141
    name: Newhaven, Weapons Shop
    type: shop
    exits:
      south: village-entrance
    boss: Nathaniel
    shop: { name: Newhaven Weapon Shop, type: specific, sells: [quarterstaff, club] }
```

and in `places/dungeon.yaml`:

```yaml
  small-cavern-2156:
    key: 1/2156
    name: Small Cavern
    type: lair
    exits:
      south: entrance
    lair: { monsters: [cave bear], max: 1, respawn: 2m }
```

- **Each room** has its key (`map/room`), name and type, an arena's player levels, its exits, what spawns there, a lair's monsters, cap and respawn time, the room's own monster (`boss`), and its shop: what it sells, or whom it trains.
- **Exits** name the room they lead to. A plain exit is just the place; any other has its `kind` (`door`, `gate`, `level`, `block_guard`, `toll`, `key`, ...) and what the game data says of it: a door's lock and bash bonus, a level range, and so on.
- **Areas** follow the game's `Area, Room` names. A room without one joins the area of the nearest room that has one, so Small Cavern, one step past `Dungeon, Entrance`, is in `dungeon`.
- **Slugs** (the keys under `rooms:`) come from the name after the area: `weapons-shop`. A name the area repeats takes its room number: Newhaven has two `Newhaven, Arena` rooms, so they are `arena-2150` and `arena-2155`.

The compiled files are what [Routines](Routines) and the gear and train rules use to find shops, trainers and lairs, and what [Walking](Walking) plans routes over.

## Naming a room

Wherever a file asks for a place, a room may be named, in the order they're tried:

1. **An alias** of your own, from `places/<area>.local.yaml` (below).
2. **A slug:** `weapons-shop`, or `dungeon:entrance` for a room in another area.
3. **The game's name**, `"Newhaven, Weapons Shop"`, while only one room has it.
4. **The key**, `1/2141`, which always works.

A name that could be several rooms is an error that lists them, so you can pick one. A routine's `places:` names the area its places are looked for in first.

### The long form

A place may also be written as the room's number with its name beside it:

```yaml
at: { room: 1/2150, name: "Newhaven, Arena" }
```

The number is what's used. The name is for you, and for `check`, which says when the world's name for that room has changed, as it would if the world were renumbered.

## Your own names: `<area>.local.yaml`

Beside each compiled file, `places/<area>.local.yaml` holds your own names for rooms. Recompiling never touches it.

```yaml
schema: 1
area: newhaven
aliases:
  arena: arena-2150                  # a slug
  road: narrow-road-2146
  bear: dungeon:small-cavern-2156    # a room in another area
  guild: 1/2147                      # a key works too
```

| Setting | Meaning |
|---|---|
| `schema` | `1`. |
| `area` | The area this file goes with. |
| `aliases` | Your names, each naming a room by slug, game name or key (not by another alias). |
| `avoid` | Rooms every walk keeps out of: the page's walks and every routine's, beside a routine's own `avoid`. Named as aliases are. A walk into an avoided room is refused, and says why. |

The map writes to this file too ([Running the Server](Running-the-Server#map)). *Save as Go To* adds an alias, and *Avoid this room* adds a room to `avoid:`, or takes it off. Each changes only its own line, so your comments and the rest of the file stay as you wrote them. The server reads the files again afterwards, so the next walk uses the change.

An alias that names no room is an error naming the file and the alias. Aliases are worth writing for any room a script uses whose slug is clumsy (`arena-2150`) or that lives in another area.
