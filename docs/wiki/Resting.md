A bot's `rest` says when it rests where it stands, and when it stops.

```yaml
rest:
  start_when_any: { hp: 50%, mp: 30% }    # start when either falls below
  stop_when_all:  { hp: 95%, mp: 100% }   # stop when both reach these
  command: rest                           # or meditate, for a class that has it
  tell_leader: true                       # @wait to the leader at the start, @ok at the end
```

| Setting | Default | Meaning |
|---|---|---|
| `start_when_any` | nothing | Start when HP or MP falls below its line. **With neither given, the bot never rests by itself.** |
| `stop_when_all` | `{ hp: 100%, mp: 100% }` | Stop once every line given is met. |
| `command` | `rest` | What it sends: `rest`, or `meditate` where the class has it. |
| `tell_leader` | `true` | With a `party.leader`, telepath `@wait` to the leader when the rest starts and `@ok` when it ends. MudPlay pauses on `@wait` as it does for a MegaMud member. |

Each line is an [amount](Values#amounts): a percentage of the maximum (`50%`) or a number of points (`40`). Either of `hp` and `mp` may be left out. A stop line below its start line, both in percent or both in points, is an error.

## How a rest goes

- **It starts only where one can be taken:** out of combat (no target, no `*Combat Engaged*` running, and not attacked within the last round), and not while poisoned. So the leader is never told to wait through a fight.
- **Whether it's resting** is read from the prompt's `%r`, which the bot's statline includes.
- **Once started it runs until the stop lines are met.** A fight or a move that stands the bot up doesn't end it: the leader goes on waiting, and the bot sends `rest` again once it's out of combat, at most once a round.
- **Poison:** `You are too sick to rest!`, and `You feel ill.` each slow tick, say the bot is poisoned. It waits 30 s after the last sign before trying again.
- `@auto-rest off` (or the page's rest button, or `automation.rest: false`) stops it resting by itself. `@auto-all off` and `@stop` do too.

## With a routine

A bot running a [routine](Routines) doesn't rest where it stands: the routine's `rest` rule walks it to a rest room first, and rests there. The rule's `until` sets when it stops, and the character's `rest.stop_when_all` is used when the rule gives none. The `command` is the character's.

## Not built yet

- Leaving a room whose spell does damage before resting.
- Fleeing a fight at low HP ([#16](https://github.com/jyurkiw/mudparty/issues/16)).
