//! The validator's traps (#93): a character file that reads and passes every schema check,
//! yet leaves part of the bot doing nothing. `check` reports each with its level (error: the
//! bot can't run; warning: part of it never does anything; note: probably not what was
//! meant), and so does the server, on the character's card and in `logs/server.jsonl`. A
//! file that doesn't read, or isn't read at all, gets a card saying so from the start.
//! On the stock world's game data.

use std::fs;

use mp_silvermere::stock_template;
use mudparty_server::{Finding, Level, Server, check, compile_places};

/// A data root on the stock world's game data and rooms, with `secrets` and the files.
fn root(secrets: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let db = stock_template().display().to_string().replace('\\', "/");
    fs::write(
        r.join("mudparty.toml"),
        format!(
            "schema = 1\nmain_character = \"Artemis\"\n[game]\nhost = \"127.0.0.1\"\nport = 2323\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    compile_places(r, None).unwrap();
    fs::write(r.join("secrets.yaml"), secrets).unwrap();
    fs::create_dir_all(r.join("characters")).unwrap();
    fs::create_dir_all(r.join("routines")).unwrap();
    for (file, text) in files {
        fs::write(r.join(file), text).unwrap();
    }
    dir
}

/// Braven's password is set; nobody else's is.
const SECRETS: &str = "accounts:\n  Braven: \"braven1\"\n";

/// The findings `check` makes of one character file.
fn findings(text: &str) -> Vec<Finding> {
    let dir = root(SECRETS, &[("characters/Braven.yaml", text)]);
    let c = check(dir.path(), &dir.path().join("characters/Braven.yaml"), None).unwrap();
    assert_eq!(c.problems, Vec::<String>::new(), "a trap isn't a problem");
    c.findings
}

/// Braven, a warrior with a login and a password, and `rest` and `combat` to add to.
fn braven(more: &str) -> String {
    format!("schema: 1\nname: Braven\nclass: Warrior\nlogin:\n  account: Braven\n{more}")
}

fn has(found: &[Finding], level: Level, field: &str, says: &str) -> bool {
    found
        .iter()
        .any(|f| f.level == level && f.field == field && f.why.contains(says))
}

#[track_caller]
fn assert_has(found: &[Finding], level: Level, field: &str, says: &str) {
    assert!(
        has(found, level, field, says),
        "wanted {level:?} at {field:?} saying {says:?}; found {found:#?}"
    );
}

#[track_caller]
fn assert_none_at(found: &[Finding], field: &str) {
    assert!(
        found.iter().all(|f| f.field != field),
        "wanted nothing at {field:?}; found {found:#?}"
    );
}

#[test]
fn a_file_with_no_traps_has_no_findings() {
    let found = findings(&braven(
        "combat:\n  targeting: [kill_order, assist_leader]\n  melee: a\nrest:\n  start_when_any: { hp: 50% }\n",
    ));
    assert_eq!(found, Vec::<Finding>::new());
}

#[test]
fn targeting_with_nothing_to_attack_with_is_a_warning() {
    // Braven on the first evening: it picked Artemis's target every round, and never swung.
    let found = findings(&braven(
        "combat:\n  targeting: [kill_order, assist_leader]\n",
    ));
    assert_has(&found, Level::Warning, "combat", "never attacks");
}

#[test]
fn a_spell_the_class_cant_cast_is_a_warning() {
    // A warrior has no magic; magic missile is a mage's.
    let found = findings(&braven(
        "combat:\n  targeting: [kill_order]\n  melee: a\n  tiers:\n    - { spell: mmis, min_mp: 5 }\n",
    ));
    assert_has(&found, Level::Warning, "combat.tiers[0].spell", "Warrior");

    // A mage can.
    let dir = root(
        "accounts:\n  Mira: \"m\"\n",
        &[(
            "characters/Mira.yaml",
            "schema: 1\nname: Mira\nclass: Mage\nlogin:\n  account: Mira\ncombat:\n  targeting: [kill_order]\n  tiers:\n    - { spell: mmis, min_mp: 5 }\nrest:\n  start_when_any: { hp: 50% }\n",
        )],
    );
    let c = check(dir.path(), &dir.path().join("characters/Mira.yaml"), None).unwrap();
    assert_eq!(c.findings, Vec::<Finding>::new());
}

#[test]
fn a_spell_past_the_class_s_magic_or_the_block_s_levels_is_a_warning() {
    // Sacrifice is priest magic of level 3; a paladin's goes to 1.
    let dir = root(
        "accounts:\n  Pell: \"p\"\n  Prue: \"p\"\n",
        &[
            (
                "characters/Pell.yaml",
                "schema: 1\nname: Pell\nclass: Paladin\nlogin:\n  account: Pell\ncombat:\n  targeting: [kill_order]\n  melee: a\n  room_tiers:\n    - { spell: sacr, min_mp: 8, min_enemies: 2 }\nrest:\n  start_when_any: { hp: 50% }\n",
            ),
            // A priest casts it, but only from level 18, and this block ends at 5.
            (
                "characters/Prue.yaml",
                "schema: 1\nname: Prue\nclass: Priest\nlogin:\n  account: Prue\ncombat:\n  targeting: [kill_order]\n  melee: a\n  by_level:\n    - levels: 1-5\n      spells:\n        - cast: sacr\nrest:\n  start_when_any: { hp: 50% }\n",
            ),
        ],
    );
    let pell = check(dir.path(), &dir.path().join("characters/Pell.yaml"), None).unwrap();
    assert_has(
        &pell.findings,
        Level::Warning,
        "combat.room_tiers[0].spell",
        "Paladin",
    );
    let prue = check(dir.path(), &dir.path().join("characters/Prue.yaml"), None).unwrap();
    assert_has(
        &prue.findings,
        Level::Warning,
        "combat.by_level[0].spells[0].cast",
        "level 18",
    );
}

#[test]
fn fight_back_alone_is_a_note() {
    let found = findings(&braven(
        "combat:\n  targeting: [kill_order, fight_back]\n  melee: a\nrest:\n  start_when_any: { hp: 50% }\n",
    ));
    assert_has(&found, Level::Note, "combat.targeting", "fight_back");
}

/// A bot that fights anything and shops in town (#89).
const SHOPS_AND_FIGHTS_ALL: &str = "combat:
  targeting:
    - priority: [\"*\"]
  melee: a
rest:
  start_when_any: { hp: 50% }
gear:
  - { item: club, use: wield }
routine:
  do:
    - gear
    - camp: { at: 1/2150 }
";

#[test]
fn attacking_everything_is_fine_once_the_room_files_name_the_keepers() {
    // The compiled room files say who keeps each shop, and a glob leaves them alone.
    let found = findings(&braven(SHOPS_AND_FIGHTS_ALL));
    assert!(
        !has(&found, Level::Warning, "combat.targeting", "shopkeepers"),
        "{found:?}"
    );
}

#[test]
fn attacking_everything_with_no_room_files_is_a_warning() {
    let dir = root(
        SECRETS,
        &[("characters/Braven.yaml", &braven(SHOPS_AND_FIGHTS_ALL))],
    );
    fs::remove_dir_all(dir.path().join("places")).unwrap();
    let c = check(dir.path(), &dir.path().join("characters/Braven.yaml"), None).unwrap();
    assert_has(
        &c.findings,
        Level::Warning,
        "combat.targeting",
        "places compile",
    );
}

#[test]
fn a_login_without_a_password_is_an_error() {
    let dir = root(
        SECRETS,
        &[(
            "characters/Tzarst.yaml",
            "schema: 1\nname: Tzarst\nlogin:\n  account: Tzarst\nrest:\n  start_when_any: { hp: 50% }\n",
        )],
    );
    let c = check(dir.path(), &dir.path().join("characters/Tzarst.yaml"), None).unwrap();
    assert_has(&c.findings, Level::Error, "login.account", "secrets.yaml");
}

#[test]
fn a_statline_the_prompt_can_t_be_read_from_is_a_warning() {
    let found = findings(&braven(
        "statline: \"[HP=%h]:\"\nrest:\n  start_when_any: { hp: 50% }\n",
    ));
    assert_has(&found, Level::Warning, "statline", "%H");
}

#[test]
fn the_party_and_remote_traps() {
    // A routine that walks the bot while a leader drags it; a leader who can't @ command it;
    // an invitation by injection from a leader who isn't played through MudPlay.
    let found = findings(&braven(
        "party:\n  leader: Grond\n  invite_by_injection: true\nrest:\n  start_when_any: { hp: 50% }\nroutine:\n  do:\n    - camp: { at: 1/2150 }\n",
    ));
    assert_has(&found, Level::Warning, "party.leader", "routine");
    assert_has(&found, Level::Note, "remote.allow", "Grond");
    assert_has(&found, Level::Note, "party.invite_by_injection", "Artemis");

    // The main character as leader, on the allow list: nothing to say.
    let found = findings(&braven(
        "party:\n  leader: Artemis\n  invite_by_injection: true\nremote:\n  allow: [Artemis]\nrest:\n  start_when_any: { hp: 50% }\n",
    ));
    assert_none_at(&found, "remote.allow");
    assert_none_at(&found, "party.invite_by_injection");
}

#[test]
fn the_resting_traps() {
    // Resting is on, nothing says when to start, and no routine rests it.
    let found = findings(&braven(""));
    assert_has(&found, Level::Note, "rest.start_when_any", "never rests");

    // An MP line for a class with no mana.
    let found = findings(&braven("rest:\n  start_when_any: { hp: 50%, mp: 30% }\n"));
    assert_has(&found, Level::Note, "rest.start_when_any.mp", "Warrior");
}

#[test]
fn a_file_the_server_doesn_t_read_is_a_warning() {
    let dir = root(
        SECRETS,
        &[(
            "characters/Braven.yml",
            &braven("rest:\n  start_when_any: { hp: 50% }\n"),
        )],
    );
    let c = check(dir.path(), &dir.path().join("characters/Braven.yml"), None).unwrap();
    assert_has(&c.findings, Level::Warning, "", "characters/Braven.yaml");
}

#[test]
fn a_finding_prints_with_its_level_file_and_field() {
    let f = Finding {
        level: Level::Warning,
        file: "characters/Braven.yaml".into(),
        field: "combat".into(),
        why: "never attacks".into(),
    };
    assert_eq!(
        f.to_string(),
        "warning: characters/Braven.yaml: combat: never attacks"
    );
}

/// The setup evening's files, as the server finds them at start.
#[tokio::test]
async fn the_server_shows_every_file_on_a_card_from_the_start() {
    let dir = root(
        SECRETS,
        &[
            // No `schema` or `name`: it doesn't read.
            ("characters/Tzarst.yaml", "login:\n  account: Tzarst\n"),
            // Named for someone else.
            ("characters/Grond.yaml", "schema: 1\nname: Grong\n"),
            // Not read at all.
            ("characters/Kade.yml", "schema: 1\nname: Kade\n"),
            (
                "characters/Braven.yaml",
                &braven(
                    "combat:\n  targeting: [kill_order, assist_leader]\nrest:\n  start_when_any: { hp: 50% }\n",
                ),
            ),
        ],
    );
    let server = Server::start(dir.path()).await.unwrap();
    let cards = server.party();
    let card = |name: &str| {
        cards
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("a card for {name}: {cards:#?}"))
    };
    assert!(card("Tzarst").config_error.is_some());
    let grond = card("Grond").config_error.as_deref().unwrap();
    assert!(grond.contains("Grong"), "{grond}");
    // Named from the data root, not by the whole path.
    assert!(grond.starts_with("characters/Grond.yaml"), "{grond}");
    assert!(cards.iter().all(|c| c.name != "Grong"));
    assert!(
        card("Kade")
            .config_error
            .as_deref()
            .unwrap()
            .contains("Kade.yaml"),
        "{:?}",
        card("Kade").config_error
    );
    assert!(has(
        &card("Braven").findings,
        Level::Warning,
        "combat",
        "never attacks"
    ));

    // And the server's log has them.
    let log = fs::read_to_string(dir.path().join("logs/server.jsonl")).unwrap();
    for want in ["Tzarst", "Grong", "Kade.yml", "never attacks"] {
        assert!(log.contains(want), "{want} in the log:\n{log}");
    }
}
