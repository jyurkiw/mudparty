## Build it

You need Rust. The repository's `rust-toolchain.toml` pins the version silvermere builds with (1.100.0), and `rustup` fetches it for you.

```powershell
git clone https://github.com/jyurkiw/mudparty
cd mudparty
cargo build --release
```

The server is `target/release/mudparty-server` (`mudparty-server.exe` on Windows). The first build takes a while, because it builds silvermere's crates too.

## The data root

The server keeps everything in one folder, the *data root*. Make one anywhere, such as `E:/mudparty-data`:

```
<data root>/
  mudparty.toml          the server's settings (you write it)
  secrets.yaml           account passwords (you write it)
  characters/
    <Name>.yaml          one file per character, named after it (you write them)
  routines/
    <name>.yaml          what a solo bot does, shared between characters (you write them)
  places/
    <area>.yaml          the compiled room files (`places compile` writes them)
    <area>.local.yaml    your own names for rooms (you write them)
  gamedata/
    gamedata.sqlite      imported from silvermere's database on first start
  mudparty.sqlite        the server's own record: statlines, lair timers, where characters were last seen
  logs/
    server.jsonl         what the server did
    <Name>/              each bot's wire, transcript, decisions and events
```

You need only `mudparty.toml`, `secrets.yaml` and a character file to start. `routines/` and `places/` matter once a bot walks or runs a routine.

## A first bot

**1. `mudparty.toml`**, saying where the game and its database are:

```toml
schema = 1

[game]
host = "127.0.0.1"
port = 2323

[gamedata]
silvermere_db = "E:/silvermere-data/silvermere.db"
```

See [Server Config](Server-Config) for the rest.

**2. `secrets.yaml`**, the account's password:

```yaml
accounts:
  Ermias: "the password"
```

**3. `characters/Ermias.yaml`**, the character:

```yaml
schema: 1
name: Ermias
class: Mage
login:
  account: Ermias
combat:
  targeting: [kill_order, { priority: ["*kobold*", "*rat"] }]
  tiers:
    - { spell: mmis, min_mp: 3 }
  melee: a
rest:
  start_when_any: { hp: 50%, mp: 20% }
```

The character must already exist in the game: mudparty logs characters in, it doesn't create them. The file must end in `.yaml` (a `.yml` is ignored), and a fighter needs its `melee: a`, or it never attacks.

**4. Compile the room files** (needed for walking and routines; harmless otherwise):

```powershell
mudparty-server places compile --root E:/mudparty-data
```

**5. Start the server:**

```powershell
mudparty-server --root E:/mudparty-data
```

It prints the web page's address (`http://127.0.0.1:7171/` by default). Open it, go to **Characters**, and press **Log in** beside Ermias. Its card on **Status** follows the bot as it connects, logs in, sets its statline and stands in the game. In the game it fights what its targeting names when it's in the room, and rests when HP or MP falls below the line.

Nobody logs in by themselves: you log characters in, one at a time or a party at once (see [Running the Server](Running-the-Server#characters)).

> **Coming with [#131](https://github.com/jyurkiw/mudparty/issues/131)–[#133](https://github.com/jyurkiw/mudparty/issues/133)** (open pull requests): the Characters page, the card's ✕, party files, and no automatic logins. Until they merge, each card has **Start** and **Stop**, and `autostart: true` starts a bot with the server.

**6. Stop it** with Ctrl-C in the server's window. Every bot logs off cleanly first.

## Where next

- A bot that follows you and takes orders: [Example: a Party](Example-A-Party).
- A bot that plays by itself: [Routines](Routines) and [Example: Newhaven](Example-Newhaven).
- Check a file before you run it: [Checking Your Files](Checking-Your-Files).
