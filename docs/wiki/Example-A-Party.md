You play your main character, Arandmoor, in MudPlay. Two bots follow you: Ermias, a Mage who casts, and Kaelen, a Warrior who melees. They join your party when they log in, attack what you attack, rest when they need to (telling you to wait), and take @ commands from you.

## The files

**`mudparty.toml`**

```toml
schema = 1
main_character = "Arandmoor"

[game]
host = "127.0.0.1"
port = 2323

[gamedata]
silvermere_db = "E:/silvermere-data/silvermere.db"
```

**`secrets.yaml`**: the bots' passwords. Arandmoor needs none: you log it in yourself.

```yaml
accounts:
  Ermias: "Ermias's password"
  Kaelen: "Kaelen's password"
```

**`characters/Arandmoor.yaml`**: your own character, with no `login`, so it never runs as a bot.

```yaml
schema: 1
name: Arandmoor
class: Warrior
```

**`characters/Ermias.yaml`**: a caster.

```yaml
schema: 1
name: Ermias
class: Mage
login:
  account: Ermias
party:
  leader: Arandmoor
  invite_by_injection: true     # mudparty types the invite for you
remote:
  allow: [Arandmoor]            # your @ commands
combat:
  targeting: [kill_order, assist_leader]
  tiers:
    - { spell: mmis, min_mp: 3 }
  melee: none                   # a caster that never swings
rest:
  start_when_any: { hp: 50%, mp: 20% }
  stop_when_all: { hp: 100%, mp: 100% }
```

**`characters/Kaelen.yaml`**: a fighter.

```yaml
schema: 1
name: Kaelen
class: Warrior
login:
  account: Kaelen
party:
  leader: Arandmoor
  invite_by_injection: true
remote:
  allow: [Arandmoor]
combat:
  targeting: [kill_order, assist_leader]
  melee: a                      # needed: without it a bot never swings
rest:
  start_when_any: { hp: 50% }
```

Check each before you run: `mudparty-server check characters/Ermias.yaml --root <data root>`.

## Playing

1. **Put the bots where you'll start.** A bot logs in where its character last was, and it can only join you in the same room. Move them to your room first if they aren't, or walk them there with the page's **Go** box once they're in.
2. **Start the server, and log the bots in** from the page's **Characters** page: press **Log in** beside each. Or drag both into a party with Arandmoor as its leader, and press **Log in party** (see [Party files](Parties-and-Remote-Commands#party-files)).

   > **Coming with [#131](https://github.com/jyurkiw/mudparty/issues/131)–[#133](https://github.com/jyurkiw/mudparty/issues/133)** (open pull requests): the Characters page, the card's ✕, party files, and no automatic logins. Until they merge, each card has **Start** and **Stop**, and `autostart: true` starts a bot with the server.
3. **Connect MudPlay to the proxy** (`127.0.0.1:2424`) and log in as Arandmoor. See [Playing Through MudPlay](Playing-Through-MudPlay).
4. **The bots join you.** Each sets its statline, sees it isn't in your party, and mudparty types `invite Ermias` and `invite Kaelen` into your session. They follow.
5. **Fight.** Attack something: the bots see `Arandmoor moves to attack <monster>.` and attack it too. Ermias casts `mmis` while it has 3 MP; Kaelen swings.
6. **Rest.** When Ermias's HP or MP falls below its line out of combat, it telepaths you `@wait`, rests until full, and telepaths `@ok`. MudPlay pauses on `@wait` as it does for a MegaMud member.

## Ordering them about

From the game, by telepath (see [@ Commands](Parties-and-Remote-Commands#the-commands)):

```
/Ermias @health
/Kaelen @kill kobold
/Ermias @auto-nuke off
/Kaelen @stop
/Kaelen @rego
/Ermias @do look
```

Or from the web page (`http://127.0.0.1:7171/`): each bot's card on **Status** has ↻ (read its file again) and ✕ (log it out), Wait and Ok, Pause and Go on, the switches, a Kill box, a Go box, and a command line.

## Things to know

- **`assist_leader` follows your lead only in the same room**, and only if you attacked within 6 s (`stale.target`).
- **A bot attacks only what its targeting names.** `kill_order` and `assist_leader` here mean the bots never start a fight of their own. To have them fight what attacks them, name monsters in `priority`: `fight_back` rarely fires yet ([#85](https://github.com/jyurkiw/mudparty/issues/85)). Don't use `priority: ["*"]` if you'll walk them through town ([#89](https://github.com/jyurkiw/mudparty/issues/89)).
- **A rest doesn't wait for you to stop.** If you walk off while a bot rests, the game drags it along as party members are, and it rests again once it can.
- **No routine here.** Party bots follow you; a routine is for a bot playing alone. One bot leading several characters by itself is 1.2 ([#59](https://github.com/jyurkiw/mudparty/issues/59)).
- **Logs:** `logs/Ermias/transcript.log` shows exactly what Ermias saw and sent. See [Logs](Logs).
