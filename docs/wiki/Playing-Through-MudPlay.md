You can play your main character in MudPlay through mudparty's proxy. MudPlay can't tell the difference, and mudparty then sees your session: your card follows your HP, MP and room, your bots can be invited for you, and your character is looked after if MudPlay drops.

## Connecting

Point MudPlay's connection at the proxy (`listen.proxy`, `127.0.0.1:2424` by default) instead of at silvermere, and log in as usual. The proxy offers the same telnet options silvermere does and passes every byte through unchanged.

**Which character this is** comes from the account name you type: the character whose file has that `login.account`, else `main_character` from `mudparty.toml`. Its card on the page then follows you as you play, and its logs record the session, your password left out.

If a bot is already playing that character, the game asks MudPlay whether to take it over, as it would without the proxy.

mudparty never changes your statline: MudPlay sets its own.

## `#` commands

In MudPlay, a line starting with `#` is for mudparty, answered by mudparty and never sent to the game:

| Command | Does |
|---|---|
| `#help` | Lists the commands. |
| `#who` | Says which characters mudparty is playing, and whether MudPlay or a bot drives each. |

Any other `#` line goes to the game as typed.

## Typing from the page

Your card on the page has a command line. A line sent there goes to the game as your character, but never into the middle of a line you're typing in MudPlay: it waits, shown as queued, until your line has gone and its prompt has come back.

## Invites typed for you

A bot whose file says `party.invite_by_injection: true` doesn't telepath `@invite` to you when you're its leader and playing through the proxy. mudparty types `invite <bot>` into your session instead, the same careful way, and the bot follows. With you playing any other way, the bot asks by telepath as usual.

```yaml
# characters/Ermias.yaml
schema: 1
name: Ermias
login:
  account: Ermias
party:
  leader: Raijin
  invite_by_injection: true
```

## When MudPlay drops

If MudPlay disconnects mid-game, your character stays in the game, idle, and its card says so. It takes the page's orders like a bot, but runs no routine and doesn't change your statline.

- The server asks the game where the character is and records it in `mudparty.sqlite`, so a downed or nearly dead character can be found and rescued. The card shows it as "last seen".
- If HP then falls below `unattended.hang_up_below`, the server records where again and hangs up.
- When you reconnect MudPlay and log in, the game asks to take the character over: answer yes.

```yaml
# characters/Raijin.yaml
schema: 1
name: Raijin
unattended:
  hang_up_below: 30%    # the default; a number of points works too, or none
```

| Setting | Default | Meaning |
|---|---|---|
| `unattended.hang_up_below` | `30%` | Hang up when HP falls below this, after recording where the character is. An [amount](Values#amounts), or `none` to never hang up. |

A percentage needs the maximum HP. If your statline doesn't show it, the most HP the session has seen stands in for it, so points are the surer choice there.

## Not built yet

- `#switch <character>` to move your MudPlay seat to another character, and the page's Play in MudPlay button ([#22](https://github.com/jyurkiw/mudparty/issues/22)).
- More `#` commands, and typing from the page into the proxy beyond the command line.
