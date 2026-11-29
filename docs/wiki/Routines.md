A bot with a routine plays by itself, with no one leading it. A routine is a list of rules read from the top: the first that applies wins, and the last is what the bot does when nothing else is due.

```yaml
# routines/newhaven-arena.yaml
schema: 1
name: newhaven-arena
places: newhaven                 # places are looked for in this area first
params:                          # a character may change these; used as ${name}
  rest_below: 50%
  bear_hp: 80%
avoid:
  rooms: [healer]                # never walked through
do:
  - gear                         # buy and put on the character's gear
  - rest:                        # below the line: walk to the road and rest
      at: road
      when: { hp_below: "${rest_below}" }
      until: { hp: 100% }
  - train: { up_to: 3 }          # train whenever the experience is there, up to level 3
  - circuit:                     # the cave bear, when its cavern has filled again
      lairs: [bear]
      when: { hp_at_least: "${bear_hp}" }
  - camp: { at: arena }          # otherwise: stay in the arena and fight what comes
```

`road`, `arena` and `bear` are aliases in `places/newhaven.local.yaml`; see [Places](Places).

## Giving a character a routine

In the character's file, one of three ways:

```yaml
routine: newhaven-arena                 # the file routines/newhaven-arena.yaml
```

```yaml
routine:
  use: newhaven-arena                   # the same file...
  with: { rest_below: 60% }             # ...with parameters of the character's own
```

```yaml
routine:                                # a one-off, written in the character's file
  do:
    - rest: { at: road, when: { hp_below: 50% } }
    - camp: { at: arena }
```

A routine is for a bot playing alone: don't give the same character a `party.leader` as well. Only a bot runs its routine; a character you're playing in MudPlay doesn't.

## The routine file

| Setting | Default | Meaning |
|---|---|---|
| `schema` | `1` | The file format. |
| `name` | the file's name | The routine's name. |
| `places` | none | The area its places are looked for in first (see [Naming a room](Places#naming-a-room)). |
| `params` | none | Its parameters and their defaults (below). |
| `avoid` | nothing | Rooms, areas and exit kinds its walks never use. See [Walking](Walking#avoiding-rooms-and-exits). |
| `prefer_not` | nothing | Rooms its walks go through only when the way round is longer by more than the given steps. See [Walking](Walking#avoiding-rooms-and-exits). |
| `do` | required | The rules, read from the top. At least one. |

## Parameters

A routine declares its parameters with their defaults under `params:`, and uses them as `${name}` in any value. A character changes them with `with:`.

```yaml
params:
  rest_below: 50%
  look: 5s
do:
  - rest: { at: road, when: { hp_below: "${rest_below}" } }
  - camp: { at: arena, look_every: "${look}" }
```

- A value that is only `${name}` takes the parameter as YAML would read it (`50%`, `20`, `4m`). One with more around it takes the text: `"spot-${n}"`.
- Write `${name}` in quotes, as above: YAML would read a bare `${` as something else.
- A character may set only parameters the routine declares, and the routine may use only parameters it declares. Anything else is an error naming it.

## How rules take turns

- **`when`** says when a rule starts. Every condition given must hold, and a rule with none always may:

  | Condition | Holds when |
  |---|---|
  | `hp_below` | HP is below this [amount](Values#amounts) |
  | `mp_below` | MP is below this |
  | `hp_at_least` | HP is at least this |
  | `mp_at_least` | MP is at least this |

- **Once started, a rule runs until it's done.** Its `when` isn't asked again on the way.
- **A rule higher up that starts to apply takes over**, once no fight is going on (never mid-fight). The rule it interrupts keeps what it knows (a circuit, its lairs' clocks) and applies again when its turn comes.
- **The last rule should be one that always applies**, usually `camp`. A rule below a `camp` would never run, and is an error.
- **A walk that fails** waits 30 s, then the routine tries again.

**The card** shows where the routine is: `checking gear`, `going to get <item>`, `getting <item>`, `going to rest`, `resting`, `going to train`, `training`, `going to <lair>`, `waiting for <lair> to fill`, `killing <monster>`, `going back to camp`, `camping`, `paused`, `nothing to do` (no rule applies), or `stuck (<why>); trying again soon`. Notes go on the card too: `trained to level 3`, `cleared Small Cavern`, `skipped club: can't afford club`.

**Pausing:** `@stop` (the page's **Pause**) pauses the routine with the rest of the bot, and calls off its walk. `@rego` (**Go on**) picks it up where it was.

## The rules

A rule is a map with one key: `- rest: { ... }`. `gear` and `train` with nothing to say may be bare words: `- gear`.

### `rest`

Walk to a room and rest there.

```yaml
- rest:
    at: road
    when: { hp_below: 50% }
    until: { hp: 100%, mp: 80% }
```

| Setting | Default | Meaning |
|---|---|---|
| `at` | required | Where to rest: a place. |
| `when` | required | When to go: it needs `hp_below` or `mp_below`. |
| `until` | the character's `rest.stop_when_all` | Rest until every line given is met. |

The bot rests with the character's `rest.command`. It doesn't rest in its camp: a routine turns off the bot's own resting where it stands, and uses this rule instead.

### `camp`

Stay in a room and fight what comes.

```yaml
- camp:
    at: arena
    look_every: 5s
```

| Setting | Default | Meaning |
|---|---|---|
| `at` | required | The camp: a place. |
| `look_every` | `5s` | How often it looks round (a bare Enter redraws the room), so it sees monsters that arrive. |

The fighting is the character's [combat](Combat) rules. A bot found away from its camp, and not walking, walks back.

### `loop`

A cycle of waypoints, walked in order and round again, as MudPlay's loops. The walks between waypoints are planned when the loop runs, so they keep to the routine's `avoid` and the local places files' `avoid`, and go round a closed way.

```yaml
- loop:
    - arena
    - { at: dungeon:entrance, no_rest: true }
    - { at: dungeon:small-cavern-2156, command: search, delay: 2s }
```

Or with a `when`, to loop only while it holds:

```yaml
- loop:
    when: { hp_at_least: 60% }
    waypoints: [arena, dungeon:entrance]
```

| Waypoint setting | Default | Meaning |
|---|---|---|
| `at` | required | The room: a place. A waypoint can be just the place. |
| `command` | none | A line sent on arriving, once a visit: `search`, `look`. |
| `delay` | `0s` | How long to stay before going on. |
| `no_rest` | `false` | A room too dangerous to sit in: no `rest` rule takes over while the bot is in it, so it moves on first. |

At each waypoint the bot fights what's there, with the character's [combat](Combat) rules, and goes on once the fight is over, the command is sent and the delay has passed. A waypoint counts as visited when the bot gets there. So when a rule above takes over, a rest say, the loop goes on afterwards from the next waypoint. A loop with no `when` always applies, so, like a camp, it ends the list. The card says `looping: to waypoint 2 of 3`, and the map numbers the waypoints `w1`, `w2`, … in the bot's colour. You can also build a loop by clicking rooms on the page's map ([Running the Server](Running-the-Server#map)), which saves it as a routine file.

### `circuit`

Visit lairs as each fills again, MudPlay Auto-Lair style. A hunt for one monster is a circuit of one lair.

```yaml
- circuit:
    lairs: [bear, 1/2152]
    respawn: { bear: 4m, 1/2152: 1m }
    wait: 1m
    pick: soonest
    when: { hp_at_least: 80% }
```

| Setting | Default | Meaning |
|---|---|---|
| `lairs` | required | The lairs, as places. At least one. |
| `respawn` | the room file's | How long after its last kill each lair fills again, keyed by the lair as `lairs:` writes it (the room number, `1/2156`, for the long form). A lair left out takes the compiled room file's `respawn`. |
| `wait` | `0s` | How long the bot will wait outside a lair for it to fill, rather than give way to the rules below. |
| `pick` | `soonest` | Which lair next: `soonest`, the nearest that will be ready when the bot gets there, else the one whose fight can start first; or `throughput`, the nearest, counting time spent waiting as free. |
| `when` | always | When it may set off. |

How it goes:

- **A lair's clock** starts at its last kill, and it's ready its `respawn` later. One not seen yet is ready now. The clocks are kept in `mudparty.sqlite`, shared by every bot, so they survive a restart.
- **The circuit applies** when a lair will be ready by the time the bot gets there (or within `wait`). It plans by the walk's length, at about 2 s a step.
- **It waits next door.** A lair fills when someone walks in, so the bot never steps in early: it walks to the lair's *wait-room*, the nearest room that isn't a lair itself and isn't avoided, and goes in when the lair is ready. The cave bear's Small Cavern opens onto the Dungeon Entrance, itself a lair, so the bear is waited for in the arena.
- **In the lair** it kills every monster there in turn, each by a kill order. Then the lair is clear and its clock starts. A visit that finds it empty starts the clock too, and so does a monster left unfought for 30 s, which is given up on.
- **A lair cut short** (a rest above took over) isn't cleared, so it's still ready afterwards.
- After each lair it plans again from where it stands. When no lair is ready, the rules below run.
- The card is told `cleared <lair>`, or `gave up on <monster> in <lair>`.
- silvermere counts respawns in whole minutes from the minute of the kill, so a lair can be a minute late; an empty visit then starts its clock again. Give a little more than the game's time if that matters.
- A room that isn't a lair needs a `respawn` given, and so does a lair at the server's default time, which the room file doesn't know. A lair with nowhere to wait is an error when the bot starts, and in `check`.

### `gear`

Keep the character's `gear:`.

```yaml
- gear                              # or, with a condition:
- gear: { when: { hp_at_least: 50% } }
```

The gear itself is in the character's file:

```yaml
gear:
  - { item: club, use: wield }
  - { item: padded vest, use: wear }
  - { item: padded pants, use: wear, at: newhaven:armour-shop }
  - { item: torch, use: light }
```

| Setting | Meaning |
|---|---|
| `item` | The item's name as the game lists it (`padded vest`). |
| `use` | `wield`, `wear`, or `light` (a torch or a lantern, lit to see in a dark room). |
| `at` | The shop to buy it at, a place. Left out, a shop the compiled room files say sells it, those in the routine's `places` area first. |

How it goes:

- **It applies when the gear wants checking:** when the routine starts, and after each rest. It sends `i` and reads what the bot carries.
- **Something carried but not in use** is put on where the bot stands: `wield`, `wear` or `light`.
- **Something missing** is bought at a shop that sells it and put on. A shop it can't walk to gives way to the next.
- Then it looks again, rather than trusting what it did. With nothing left to do, it's done until the next rest.
- **An item it can't get** (it can't afford it, the shop won't sell it, the bot can't use it, no shop sells it, or there's no way to one) is skipped, said on the card, and not tried again until the bot restarts.
- Put `gear` at the top of a new character's routine, so it gears up before it fights.
- A torch that burns out is replaced only at the next check, after a rest ([#86](https://github.com/jyurkiw/mudparty/issues/86)).

### `train`

Train a level whenever the experience for it is there.

```yaml
- train                              # or:
- train: { at: guild, up_to: 3 }
```

| Setting | Default | Meaning |
|---|---|---|
| `at` | a trainer from the room files | The trainer: a place. Left out, the first of the compiled room files' trainers for the character's `class:` (or any class), those in the routine's `places` area first. |
| `up_to` | as far as the trainer goes | The highest level to train to. 2 or more. Put an arena's top level here, since a level above it locks the bot out. |
| `when` | always | When it may go. |

How it goes:

- The bot asks the game with `exp`, then counts what it gains. With enough for the next level, and the next no higher than `up_to`, it walks to the trainer and sends `train`.
- After a level it waits there for the new level's experience, then trains again or goes on.
- **No money**, or the game saying the experience isn't there, is noted on the card and tried again in 5 minutes. (Newhaven's Adventurer's Guild charges 5 silver a level.)
- **A trainer that won't train the bot** (another class's, or a level outside its range) gives way to the next. With none left, training stops until the bot restarts.
- Past `up_to` the bot goes on with the rules below. Stopping the routine at the cap instead is [#82](https://github.com/jyurkiw/mudparty/issues/82).

## What's checked

When a routine is read:
- it has at least one rule, and no rule sits below one that always applies;
- a `rest` says `when` (`hp_below` or `mp_below`);
- a circuit has lairs, and its `respawn` names only its own lairs, each more than `0s`;
- `train`'s `up_to` is 2 or more;
- amounts are between 0% and 100%, or 0 points or more;
- `avoid.exits` are exit kinds the room files know.

When the bot starts, every place is looked up, and one that doesn't name a room stops the bot, with its name on the card. `mudparty-server check` does all of this before you run it, and also proves every place can be walked to. See [Checking Your Files](Checking-Your-Files).

## Not built yet

- Sweeps of an area ([#68](https://github.com/jyurkiw/mudparty/issues/68)), exact `steps:` for a loop, and MegaMud path imports.
- A boss's early spawn window in circuits ([#80](https://github.com/jyurkiw/mudparty/issues/80)).
- A circuit's `when` is checked as it sets off, so a bot worn below it on the way still goes in ([#88](https://github.com/jyurkiw/mudparty/issues/88)).
- Fleeing a fight ([#16](https://github.com/jyurkiw/mudparty/issues/16)).
- One bot running several characters together: the 1.2 party director ([#59](https://github.com/jyurkiw/mudparty/issues/59)).
