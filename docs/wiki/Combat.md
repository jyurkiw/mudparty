A bot's `combat` says what it attacks and with what. The engine looks at the room on every prompt and every combat line, and sends a command only when it would change what's happening.

```yaml
combat:
  targeting:                     # what to attack: the first rule naming a monster here wins
    - kill_order
    - priority: ["*shaman*", "*mage*", "acolyte"]
    - assist_leader
    - fight_back
  by_level:                      # spells and heals, planned by level
    - levels: 1-7
      spells:
        - cast: mmis
    - levels: 8-
      heals:
        - cast: mihe
          when: { hp_below: 60% }
      spells:
        - cast: fbal
          when: { enemies: 3-, min_mp: 40% }
        - cast: lbol
          when: { min_mp: 25% }
        - cast: mmis
  melee: a                       # the attack command when no spell fits; none by default
```

With no `combat` at all, a bot never attacks.

## Targeting

`targeting` is a list of rules read from the top. The first rule that names a monster in the room wins. A rule with no value may be written as its bare name: `- kill_order` is `- kill_order: true`, and `- kill_order: false` turns it off.

| Rule | Picks |
|---|---|
| `kill_order` | The monster an `@kill <name>`, or the page's **Kill** box, named, until it dies. |
| `priority: [names]` | Monsters by name, in the order listed. Each is a case-blind glob: `*` stands for anything, so `"*kobold*"` takes `large kobold thief`, and `"*rat"` takes `fat giant rat`. |
| `assist_leader` | What the party leader is attacking, from the leader's `<Leader> moves to attack <target>.` and `moves to cast <spell> upon <target>.` lines, if the leader did so within `stale.target` (6 s; see [Server Config](Server-Config#stale)). |
| `fight_back` | A monster that has attacked the bot. |

What the engine knows of the room:

- **Its monsters** come from the room display's `Also here:` line. A name counts as a monster only if it is a monster name from the game data, or ends with one (`large kobold` is a `kobold`), so a player is never attacked by mistake.
- **A monster that leaves** (`<monster> just left to the north.`, or upwards, downwards) comes off the list, and a target that ran is let go.
- **A monster that arrives** is seen from its arrival line, though each monster's is its own words (`A angry giant rat creeps into the room from nowhere.`, `kobold moves into the room from the east.`): the monster is the longest run of words before `into the room` that's a monster's name, whatever source follows. A player walking in isn't one.
- **The leader's target** is taken as here as soon as the leader attacks it (`<Leader> moves to attack <target>.`), seen arriving or not, so a party bot that never looks round still assists against every newcomer.
- **A kill** is the experience line (`You gain 40 experience.`), or, past the experience a character may hold untrained, `You have progressed too far without training to acquire anymore experience!` in its place. On a kill the bot picks its next target at once, and never casts at the corpse.
- **Once picked, a target is kept** until it dies or leaves, so the bot doesn't flip between monsters. A kill order takes over at once.
- **Shared names:** the game attacks the first monster of a name, so two `kobold`s are fought in the game's order.

**Two cautions**:
- **`fight_back` takes what attacks the bot.** A monster's attack is read from its own words, hit or miss (`The kobold thief stabs you for 4 damage!`, `Kobold swings at you with club.`): a line that starts with a monster's name and names *you*. `<monster> moves to attack you!` counts too. A monster the bot hadn't seen come in joins the room as it attacks. A look (`… is looking at you.`) isn't an attack ([#85](https://github.com/jyurkiw/mudparty/issues/85)).
- **A glob never picks a room's keeper.** Shopkeepers, guards and bosses are monsters to the game. The compiled room files (`places compile`) say who keeps each room, and a `priority` glob, `"*"` included, leaves them alone unless it names one outright (`priority: [nathaniel]`). `kill_order`, `assist_leader` and `fight_back` still take one, so a keeper that attacks is fought back. Without compiled room files nobody is known as a keeper, and `check` warns about `"*"` on a bot that shops ([#89](https://github.com/jyurkiw/mudparty/issues/89)).

## Spells by level

```yaml
combat:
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

The first block whose `levels` hold the bot's level is used, and its spells are read from the top: the first rule that applies, that MP can pay for (the cost comes from the game data), that has casts left and that works on the target is cast. When none does, the bot uses `melee`, or does nothing with `none`. As MP comes back it climbs back up the list.

| Setting | Meaning |
|---|---|
| `levels` | The levels the block is for: `1-7`, `8-` (8 and up), `-7`, or one level. |
| `spells` | Attack spells, top down. |
| `heals` | Heals, top down, tried before the attacks (below). |
| `cast` | The spell's cast code (`mmis`, `lbol`). |
| `when` | Every condition given must hold (below). |
| `max_casts` | How many times to cast it: at each monster for a single-target spell, in the room until it's clear for a room spell. |

**`when`** for a spell:

| Condition | Holds when |
|---|---|
| `min_mp` | MP is at least this: points, or a share of the maximum (`40%`). The spell's cost must be met too. |
| `enemies` | This many monsters are in the room, a range like `levels`. |
| `monsters` | A monster matches one of these case-blind globs: the target for a single-target spell, anyone in the room for a room spell. |
| `routine` | The bot runs one of these routines, by name. |

- **Room spells**: the game data says which spells go at the whole room; they're cast bare.
- **Counting casts**: from the game's own lines (the spell's message, or the failed or resisted cast), never from what was sent, since a spell repeats every round by itself.
- **The level** comes from `exp`. The bot asks for it once it's in the game, and starts no fight until it knows.
- **`check`** names any cast code the game data hasn't.

## Heals

```yaml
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

A block's heals come before its attacks, at most one heal a round.

| Setting | Meaning |
|---|---|
| `on` | Whom it's for: `self` (the default); `party`, the other characters this server runs, while the room lists them here; or names. |
| `when.hp_below` | The target's HP line, a share or points. Needed. |
| `when.min_mp` | The healer's own MP held in reserve. |
| `when.allies` | How many are below the line: for a party spell, everyone in the party here, the healer too. By default a party spell goes when one of them is. |
| `when.enemies`, `when.routine` | As for spells. |

- **Who goes first**: the most hurt, by share of their maximum. A heal for the healer goes out as the bare code.
- **Where HP comes from**: each character's own prompts, passed on by the server, so players the server doesn't run aren't healed. A share needs the maximum, which the bot's statline shows (`%H`).
- **In a fight** a heal breaks off silvermere's auto-combat, so the bot takes its attack up again the round after.
- Heals stop with `@auto-combat off`, but not with `@auto-nuke off`.

## Spell tiers (the older form)

`tiers` and `room_tiers` still work: they're read as a block for every level after the `by_level` blocks.

```yaml
tiers:
  - { spell: lbol, min_mp: 60 }
  - { spell: mmis, min_mp: 5 }
```

Every round the bot casts the first tier whose `min_mp` its MP meets and whose cost it can pay (the cost comes from the game data). As MP falls the choice drops down the list, and it climbs back as MP comes back.

| Setting | Meaning |
|---|---|
| `spell` | The spell's cast code, the short word the game accepts (`mmis`, `lbol`). |
| `min_mp` | Cast it only while MP is at least this. 0 or more. |

- A spell repeats every round by itself, so the bot sends a cast only when the choice changes, and at most one change a round.
- `Your spell has no effect on <monster>.` marks that spell useless against that monster for the session, and the bot moves to the next tier, then to melee. `Your weapon has no effect against this monster!` marks melee the same way.
- With `nuke` switched off (`@auto-nuke off`), no spell is cast; the bot uses `melee`.

## Room spells

```yaml
room_tiers:
  - { spell: fbal, min_mp: 40, min_enemies: 3 }
```

A room tier is cast (its bare cast code) when at least `min_enemies` monsters are in the room and its `min_mp` and cost are met. Room tiers come before single-target tiers. A room spell is never cast at fewer monsters than its `min_enemies`, even when nothing else can hurt the target.

| Setting | Meaning |
|---|---|
| `spell` | The cast code. |
| `min_mp` | Cast only while MP is at least this. |
| `min_enemies` | At least this many monsters here. 1 or more. |

## Melee

```yaml
melee: a
```

The command for a plain attack when no tier fits, sent as `<command> <target>`: `a`, or `bs` for a backstab. **The default is `none`: a bot with no `melee` never attacks with its weapon.** Casters may leave it so; fighters must set it.

## Fleeing

```yaml
flee_below: 25%      # points (40) or a share of max HP; none by default
```

Below this HP while under attack, the bot steps out of the room ([#16](https://github.com/jyurkiw/mudparty/issues/16)). silvermere has no flee command: walking out of a room breaks the bot's combat off, though a monster may follow. The bot goes back the way it came when it knows it, or else through the room's obvious exits in turn, trying the next if a step doesn't take it out after 3 seconds (a closed door, a guard). If a monster follows and attacks, it steps on again. While HP is below the line it starts no new fight, so a routine's `rest` rule can take it to rest once it's away. The card says `fleeing at HP 12: up`.

Being "under attack" means fighting, or a monster that attacked the bot is in the room.

## Stealth opener

```yaml
stealth_opener:
  spell: mmis
  require: sneaking    # sneaking | hidden | either
```

Read from the file, but not used yet: the Avenger and Assassin spell backstab is [#11](https://github.com/jyurkiw/mudparty/issues/11).

## Switches

| Switch | Effect | How |
|---|---|---|
| Combat off | Picks no fights; still reads the room. | `automation.combat: false`, `@auto-combat off`, the page's combat button |
| Nuke off | Melee only. | `automation.nuke: false`, `@auto-nuke off`, the page's nuke button |
| A `@wait` hold | Picks no new fight; the fight going on goes on, and so does a kill order. | `@wait` / `@ok`, the page's **Wait** / **Ok** |
| `@stop` | Pauses combat with everything else. | `@stop` / `@rego`, the page's **Pause** / **Go on** |

## Known oddities

