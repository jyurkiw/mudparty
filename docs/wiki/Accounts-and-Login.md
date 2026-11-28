## `secrets.yaml`

Each account's password, by account name, at the top of the data root. It is kept apart so you can share the rest of the data root without it. The server never writes a password to a log or shows it on the page.

```yaml
accounts:
  Ermias: "Ermias's password"
  Kaelen: "Kaelen's password"
```

A character's file names its account in `login.account`; the password is looked up here.

## `login`

A character file with a `login` can run as a bot. The main character you play in MudPlay has none.

```yaml
login:
  account: Ermias              # required; its password is secrets.yaml → accounts.Ermias
  steps: default-silvermere    # the default; or a list of {wait, send}
  takeover: true               # the default
```

| Setting | Default | Meaning |
|---|---|---|
| `account` | required | The account name typed at `Username:`. |
| `steps` | `default-silvermere` | How the login dialogue goes: silvermere's own, or the steps you write (below). |
| `takeover` | `true` | When the game says the account is already logged on, answer `Y`, closing the other connection (usually a link left over from a crash). With `false` the bot answers `N` and stops, saying why. |

### silvermere's dialogue

`default-silvermere` waits for `Username:` and sends the account, waits for `Password:` and sends the password, answers `M` at `Make your selection (X to exit):` and `E` at `[MAJORMUD]:`, and is in the game at the first prompt, or at the room's `Obvious exits:` line, whichever comes first. The room counts because a prompt is known only by its shape, and the character's own statline may be one mudparty can't read, or empty; once in, the bot sets its own statline, which brings the prompt back. (The room rule arrives with [PR #138](https://github.com/jyurkiw/mudparty/pull/138); until it merges, only a prompt counts.)

A login that fails stops the bot, and its card says why. It isn't tried again by itself; log it in again from the Characters page when you've fixed the cause (its card stays on Status with the reason until you dismiss it):

- the account name or password was refused (`Invalid Credentials`);
- the account is locked for some minutes (`Too many failed logins`);
- the account has no password yet;
- the account is already logged on, and `takeover` is off;
- the other connection didn't close in time after a takeover: try again in a minute;
- **the credential guard:** once the name (or the password) has been sent and the next prompt has come, the game asking for it a second time stops the login rather than sending it again;
- a timeout: each step waits up to 30 s, and the reason says what it was waiting for.

### Written steps

A game with a different dialogue is written as `login.steps`: each step waits for some text and then sends a line, with `{account}` and `{password}` filled in.

```yaml
login:
  account: Ermias
  steps:
    - { wait: "Username:", send: "{account}" }
    - { wait: "Password:", send: "{password}" }
    - { wait: "Make your selection (X to exit):", send: "M" }
    - { wait: "[MAJORMUD]:", send: "E" }
```

- A step's `wait` may come in a finished line or in a line still waiting for an answer (a prompt with no line end).
- A line with `{password}` in it goes as a secret, kept out of the logs.
- The bot is in the game at the first prompt, or the room's `Obvious exits:` line, after the last step (the room rule arrives with PR #138).
- The game's refusals, the credential guard and the 30 s step timeout hold as for silvermere's dialogue.
- The takeover question isn't answered unless a step answers it.
- `steps` must have at least one step, and each `wait` some text.

## Reconnecting

A bot whose link drops connects again after 5 s, then 10 s, then 30 s, then every 60 s, unless it was logging off. A bot logged out because someone else logged the character in isn't reconnected, so it doesn't fight them for it.

## The statline

A bot reads its HP and MP from the prompt, so it sets a statline it can read:

```yaml
statline: "[HP=%h/%H,MA=%m/%M]:%r"    # the default
statline_restore: true                # the default
```

| Setting | Default | Meaning |
|---|---|---|
| `statline` | `"[HP=%h/%H,MA=%m/%M]:%r"` | The template a bot sets with `set statline full custom`. Any template the prompt reader can read will do; it must stay on one line (`%n` isn't allowed), and silvermere keeps the first 60 characters. |
| `statline_restore` | `true` | Put the character's own statline back when the bot logs off cleanly. |

The tokens, as silvermere expands them:

| Token | Is |
|---|---|
| `%h`, `%H` | HP, and the maximum |
| `%m`, `%M` | mana or kai, and the maximum |
| `%x`, `%X` | experience, and the experience still needed |
| `%c` | all coins, in copper farthings |
| `%i` | first name |
| `%w` | the evil warning setting |
| `%r` | ` (Resting) ` or ` (Meditating) ` |
| `%%` | a `%` |
| `%f0`–`%f7`, `%b0`–`%b7` | foreground and background colours |
| `%B %N %U %L %R %d` | other display codes |

**A bot leaves the character as it found it.** After logging in it reads the character's statline with `pro` and keeps it in `mudparty.sqlite`, sets its own, and puts the original back when it logs off cleanly. If the character already has the bot's statline, it sends nothing. After a crash the saved statline stays, and goes back at the next clean logoff. `statline_restore: false` leaves the bot's statline on.

Two limits:
- A custom statline comes back as `full custom`, since `pro` doesn't say whether it was `custom` or `full custom`.
- A character whose statline is `Off` gets no prompt from silvermere, so a bot can't finish logging it in ([#50](https://github.com/jyurkiw/mudparty/issues/50)). Turn it on in the game first.

A character you play in MudPlay keeps MudPlay's statline: mudparty never changes it.
