One bot runs a Warrior through Newhaven's arena by itself, from a new character to level 3. This is mudparty's 1.0 goal. The files are in the repository's [`examples/newhaven`](https://github.com/jyurkiw/mudparty/tree/main/examples/newhaven), and a whole-system test runs them on silvermere's stock world.

## What the bot does

1. Logs in, by login steps written out in its file.
2. Buys a club, the padded set and a torch, puts them on, and lights the torch.
3. Trains at the Adventurer's Guild whenever it has the experience, up to level 3, since a fourth level locks it out of the arena.
4. Kills the cave bear in the Small Cavern when it's there and HP is at least 80%: through the arena's locked north door, which it bashes, with the torch to see by (the cavern is dark).
5. Otherwise camps in the arena, fighting Newhaven's monsters by name.
6. Below half its HP, walks up to Narrow Road, rests to full, and comes back.

## Setting it up

1. Copy the example's `characters`, `routines` and `places` folders into your data root.
2. Compile the room files: `mudparty-server places compile --root <data root>`.
3. Give the account's password in `secrets.yaml`:
   ```yaml
   accounts:
     Ermias: "the password"
   ```
4. Check it: `mudparty-server check characters/Ermias.yaml --level 1 --root <data root>` should say it's fine.
5. Start the server and press **Log in** beside Ermias on the Characters page.

The character must exist in the game and stand somewhere it can walk to Newhaven from. A Warrior with its creation points in strength, health and agility stands a fair chance against the bear at level 3; one with none spent loses to it.

## `characters/Ermias.yaml`

```yaml
# A new Warrior who runs Newhaven's arena loop by itself.
schema: 1
name: Ermias
class: Warrior
login:
  account: Ermias
  # silvermere's own dialogue, written out.
  steps:
    - { wait: "Username:", send: "{account}" }
    - { wait: "Password:", send: "{password}" }
    - { wait: "Make your selection (X to exit):", send: "M" }
    - { wait: "[MAJORMUD]:", send: "E" }
combat:
  # What the routine sends it to kill, then Newhaven's arena and dungeon monsters by
  # name ("large acid slime" fits "*acid slime"). `"*"` would do too: a glob never
  # picks a room's keeper, such as a shopkeeper (#89).
  targeting:
    - kill_order
    - priority:
        - "*cave bear"
        - "*acid slime"
        - "*kobold thief"
        - "*carrion beast"
        - "*filthbug"
        - "*lashworm"
        - "*giant rat"
  melee: a
gear:
  - { item: club, use: wield }
  - { item: padded vest, use: wear }
  - { item: padded pants, use: wear }
  - { item: padded helm, use: wear }
  - { item: padded gloves, use: wear }
  - { item: padded boots, use: wear }
  # The Small Cavern is too dark to see the cave bear in without one.
  - { item: torch, use: light }
routine: newhaven-arena
```

The `login.steps` here are silvermere's own dialogue, written out to show the shape; leaving `steps` out does the same.

## `routines/newhaven-arena.yaml`

```yaml
# Newhaven's arena loop (1.0, #57): gear up from the shops, train to level 3 at the
# Adventurer's Guild, fight in the arena, rest on Narrow Road when hurt, and kill the
# cave bear in the Small Cavern whenever it has come back.
schema: 1
name: newhaven-arena
places: newhaven
params:
  rest_below: 50%
  bear_hp: 80%
do:
  # Buys and puts on the character's `gear:` when it starts and after each rest.
  - gear
  # Below the line: up the stairs to Narrow Road, rest, and back.
  - rest:
      at: road
      when: { hp_below: "${rest_below}" }
      until: { hp: 100% }
  # The arena takes levels 1 to 3; level 4 would lock the bot out.
  - train: { up_to: 3 }
  # The cave bear, when its cavern has filled again and HP allows. Its wait-room is the
  # arena, since the Dungeon Entrance between is a lair of its own.
  - circuit:
      lairs: [bear]
      when: { hp_at_least: "${bear_hp}" }
  # Otherwise: stay in the arena and fight what comes.
  - camp: { at: arena }
```

The order matters: rules are read from the top, and the first that applies wins. `gear` comes first so the bot never fights unarmed; `rest` comes before `train` and the circuit, so a hurt bot rests before anything else; `camp` is last, since it always applies.

## `places/newhaven.local.yaml`

```yaml
# Names of our own for Newhaven rooms the compiled file can't name alone.
schema: 1
area: newhaven
aliases:
  arena: arena-2150
  road: narrow-road-2146
  bear: dungeon:small-cavern-2156
```

Newhaven has two arenas (2150, and a 1-1 arena below it at 2155) and two Narrow Roads, so the compiled slugs carry room numbers. The aliases give them plain names, and `bear` names the cavern in the `dungeon` area.

## Making it your own

- **Another character** can run the same routine with its own lines:
  ```yaml
  routine:
    use: newhaven-arena
    with: { rest_below: 60%, bear_hp: 90% }
  ```
- **The bear's respawn:** the room file says 2 minutes. If yours differs, give the circuit `respawn: { bear: 4m }`.
- **A caster** adds `tiers:` to its `combat` (see [Combat](Combat#spell-tiers)) and `mp_below` to the rest rule's `when`.
- **What it can't do yet:** it doesn't flee a fight going badly ([#16](https://github.com/jyurkiw/mudparty/issues/16)), and the kobolds of the Dungeon Entrance, on the way to the bear, can wear it below the bear line after it has set off ([#88](https://github.com/jyurkiw/mudparty/issues/88)).
