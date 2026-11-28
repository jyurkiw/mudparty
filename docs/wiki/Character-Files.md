One YAML file per character in `characters/`, named after it: `characters/Ermias.yaml` for Ermias. A file with a `login` can run as a bot; one without (your main character's) can't.

**The extension must be `.yaml`.** A `characters/Ermias.yml` is ignored without a word, and no card appears.

The server watches `characters/`. An edited file shows on the character's card at once, and a file that doesn't read shows its error there. A running bot takes a new `statline` straight away; for any other change, press the card's ↻ (see [reloading a file](Running-the-Server#reloading-a-file)).

**A bot needs a way to attack.** `targeting` only picks the target. Without `melee: a` (or spell `tiers`), the bot picks targets and never attacks, and nothing says why ([#93](https://github.com/jyurkiw/mudparty/issues/93) is a validator to catch traps like this).

## A bot that follows you

```yaml
schema: 1
name: Ermias
class: Mage
login:
  account: Ermias
party:
  leader: Raijin
remote:
  allow: [Raijin]
combat:
  targeting: [kill_order, assist_leader, fight_back]
  tiers:
    - { spell: mmis, min_mp: 3 }
  melee: a
rest:
  start_when_any: { hp: 50%, mp: 20% }
```

## A bot that plays by itself

```yaml
schema: 1
name: Ermias
class: Warrior
login:
  account: Ermias
combat:
  targeting: [kill_order, { priority: ["*kobold*", "*rat"] }]
  melee: a
gear:
  - { item: club, use: wield }
  - { item: padded vest, use: wear }
  - { item: torch, use: light }
routine: newhaven-arena
```

## Your main character

The character you play in MudPlay needs only a name, and no `login`:

```yaml
schema: 1
name: Raijin
class: Warrior
```

Name it in `mudparty.toml` as `main_character` (see [Server Config](Server-Config)).

## Every setting

| Setting | Default | Meaning | More |
|---|---|---|---|
| `schema` | required | The file format. Must be `1`. | |
| `name` | required | The character's first name, as the game knows it. The file is named after it. | |
| `class` | none | The class, by its game name (`Warrior`, `Mage`). Shown on the card, and used to find a trainer that trains this class. | [Routines](Routines#train) |
| `autostart` | `false` | No longer used: log characters in from the Characters page. Still read, so older files load, and the editor warns about it. (Until [#131](https://github.com/jyurkiw/mudparty/issues/131) merges, it starts the bot with the server.) | [Running the Server](Running-the-Server#characters) |
| `login` | none | How the bot logs in. Without it the character can't run as a bot. | [Accounts and Login](Accounts-and-Login) |
| `statline` | `"[HP=%h/%H,MA=%m/%M]:%r"` | The statline a bot sets so it can read its HP and MP. | [Accounts and Login](Accounts-and-Login#the-statline) |
| `statline_restore` | `true` | Put the character's own statline back on a clean logoff. | [Accounts and Login](Accounts-and-Login#the-statline) |
| `party` | no leader | Whose party to join after login. A party file's leader takes its place. | [Parties](Parties-and-Remote-Commands) |
| `remote` | nobody allowed | Who may send it @ commands, and on which channels. | [@ Commands](Parties-and-Remote-Commands#-commands) |
| `automation` | all on | Whether combat, attack spells and resting start switched on. | below |
| `combat` | no rules | What it attacks, and with what. | [Combat](Combat) |
| `rest` | never starts | When it rests, and when it stops. | [Resting](Resting) |
| `unattended` | `hang_up_below: 30%` | For a character you play in MudPlay, when MudPlay drops. | [Playing Through MudPlay](Playing-Through-MudPlay#when-mudplay-drops) |
| `routine` | none | A routine for it to run by itself. | [Routines](Routines) |
| `gear` | none | What it carries, kept by a routine's `gear` rule. | [Routines](Routines#gear) |

## `automation`

The switches a bot starts with. Each can be flipped while it runs, by an @ command or the web page's buttons, and stays as set across reconnects until the bot is stopped.

```yaml
automation: { combat: true, nuke: true, rest: true }   # the defaults
```

| Switch | Default | Off means | Flipped by |
|---|---|---|---|
| `combat` | `true` | It picks no fights; it still reads the room. | `@auto-combat`, the page's combat button |
| `nuke` | `true` | It attacks with `melee` only, casting no attack spells. | `@auto-nuke`, the page's nuke button |
| `rest` | `true` | It doesn't rest by itself. | `@auto-rest`, the page's rest button |

`@auto-all off` (the page's all button) turns all three off at once, and `@auto-all on` brings back what was on. The combat and rest engines are built from the file even when a switch starts off, so turning it on later has something to run.

## Checking a file

`mudparty-server check characters/Ermias.yaml --level 1` prints the file as the server reads it, every default filled in, and says what would stop it. See [Checking Your Files](Checking-Your-Files).
