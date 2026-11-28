Everything a bot sees and does is written down, in `logs/` under the data root. Passwords never are.

```
logs/
  server.jsonl          what the server did: bots started and stopped, files changed, errors
  Ermias/
    wire.jsonl          the raw bytes, both ways
    transcript.log      the game's text as a player would read it, with what was sent
    decisions.jsonl     what the bot decided, and why
    events.jsonl        connecting, logging in, the party, rests, switches, going offline
```

| Stream | Format | Use it for |
|---|---|---|
| `transcript.log` | plain text, a timestamp on each line | Reading what happened, as on a screen. A line sent shows as `> line [who]`: `[engine]` for the bot itself, `[web]` from the page, `[remote:Raijin]` from an @ command, `[user]` typed by you in MudPlay, `[inject]` put into your MudPlay session by mudparty. |
| `events.jsonl` | one JSON record a line | The big moments: in the game, joined the party, rest started, a switch flipped, offline and why. |
| `decisions.jsonl` | one JSON record a line | Why the bot did something: the target it picked, the tier it cast, the routine's choices. |
| `wire.jsonl` | one JSON record a line | The exact bytes, for a parsing bug. |
| `server.jsonl` | one JSON record a line | The server: bots started and stopped, file changes, config errors. |

A character played through the proxy has the same four streams for your session.

A good place to start when a bot does something odd is its `transcript.log` around the time, then `decisions.jsonl` for why.

## How the files roll

Each stream rolls by size, keeping a few files plain and a few more zipped. For `transcript.log` with the defaults (two plain, three zipped):

```text
transcript.log      the live file
transcript.1.log    the one before it
transcript.2.zip    older, zipped
transcript.3.zip
transcript.4.zip    the oldest, deleted when the next one is archived
```

Set the sizes and counts in `mudparty.toml`'s `[logging]`, for all streams or one at a time; see [Server Config](Server-Config#logging).
