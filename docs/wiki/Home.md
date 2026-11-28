mudparty is a party client and server for MajorMUD on [silvermere](https://github.com/jyurkiw/silvermere). You play your main character in MudPlay, and mudparty runs the rest of the party as headless bots, each with its own link to the game. A bot can also run a character by itself, through a routine written in YAML.

This wiki covers every setting and every script you write by hand. Until the web page can build character files (milestone 1.1, [#95](https://github.com/jyurkiw/mudparty/issues/95)), you write all of mudparty's files yourself.

## Start here

1. [Getting Started](Getting-Started): build it, lay out a data root, and run a first bot.
2. [Example: a Party](Example-A-Party): your main character in MudPlay, with bots that follow you, fight and rest.
3. [Example: Newhaven](Example-Newhaven): one bot that gears up, trains, and runs Newhaven's arena alone.

## The files

| File | What it is | Page |
|---|---|---|
| `mudparty.toml` | The server's settings | [Server Config](Server-Config) |
| `secrets.yaml` | Account passwords | [Accounts and Login](Accounts-and-Login) |
| `characters/<Name>.yaml` | One per character | [Character Files](Character-Files) |
| `routines/<name>.yaml` | What a solo bot does | [Routines](Routines) |
| `places/<area>.yaml` | Room files, compiled from the game | [Places](Places) |
| `places/<area>.local.yaml` | Your own names for rooms | [Places](Places) |

## What a bot can do

- [Accounts and Login](Accounts-and-Login): logging in, written login steps, and the statline.
- [Combat](Combat): targeting rules, spells and heals by level, melee, and stealth openers.
- [Resting](Resting): when to rest and when to stop.
- [Parties and @ Commands](Parties-and-Remote-Commands): following a leader, party files, and taking orders by telepath.
- [Walking](Walking): routes, doors, and rooms and exits to avoid.
- [Routines](Routines): rest, camp, circuits of lairs, gear, and training.

## Running it

- [Running the Server](Running-the-Server): the commands, the web page, and stopping cleanly.
- [Playing Through MudPlay](Playing-Through-MudPlay): the proxy, `#` commands, and what happens when MudPlay drops.
- [Checking Your Files](Checking-Your-Files): JSON Schemas for your editor, and `mudparty-server check`.
- [Logs](Logs): what each bot records, and how the files roll.

## Reference

- [Values](Values): durations, sizes, amounts like `50%`, and places.
- [Known Limits](Known-Limits): what isn't built yet, and the open issues to know about.

The design is in [design/architecture.md](https://github.com/jyurkiw/mudparty/blob/main/design/architecture.md), and the work is tracked in the [issues](https://github.com/jyurkiw/mudparty/issues).
