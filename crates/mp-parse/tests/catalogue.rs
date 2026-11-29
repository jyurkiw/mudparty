//! The text guard (design §10.2): every pattern names the silvermere catalogue entry it
//! reads, and is checked here against that entry as silvermere renders it.

use std::collections::BTreeSet;

use mp_parse::{Event, PartyRow, Rank, Rest, classify, pattern_keys};
use silvermere_auth::login::AuthMsg;
use silvermere_text::msg::CATALOGUE_TOML;
use silvermere_text::{Msg, Palette, render};

/// A catalogue key, its renderings, and the events each must parse to.
type Case = (&'static str, Vec<Vec<u8>>, Vec<Event>);

/// The events `bytes` produce, line by line, the unfinished last line included.
fn events(bytes: &[u8]) -> Vec<Event> {
    let mut x = mp_text::Extractor::new();
    let mut lines = x.feed(bytes);
    lines.extend(x.pending());
    lines.iter().filter_map(|l| classify(&l.plain)).collect()
}

fn s(v: &str) -> String {
    v.to_owned()
}

/// A game message, with what it must parse to in every palette.
fn msg(key: &'static str, m: Msg, want: Vec<Event>) -> Case {
    let bytes = (0..4)
        .map(|p| render(&m, Palette::new(p).unwrap()).bytes)
        .collect();
    (key, bytes, want)
}

/// A login message from silvermere-auth's catalogue.
fn auth(key: &'static str, m: AuthMsg, want: Vec<Event>) -> Case {
    assert_eq!(format!("auth:{}", m.key()), key);
    (key, vec![m.text().into_bytes()], want)
}

fn cases() -> Vec<Case> {
    use Event as E;
    vec![
        // login (silvermere-auth/messages/auth.toml)
        auth(
            "auth:username_prompt",
            AuthMsg::UsernamePrompt,
            vec![E::UsernamePrompt],
        ),
        auth(
            "auth:password_prompt",
            AuthMsg::PasswordPrompt,
            vec![E::PasswordPrompt],
        ),
        auth(
            "auth:invalid_credentials",
            AuthMsg::InvalidCredentials,
            vec![E::InvalidCredentials],
        ),
        auth(
            "auth:account_locked",
            AuthMsg::AccountLocked { minutes: 12 },
            vec![E::AccountLocked { minutes: 12 }],
        ),
        auth(
            "auth:duplicate_login",
            AuthMsg::DuplicateLogin,
            vec![E::DuplicateLogin],
        ),
        auth(
            "auth:takeover_prompt",
            AuthMsg::TakeoverPrompt,
            vec![E::DuplicateLogin, E::TakeoverQuestion],
        ),
        auth(
            "auth:takeover_question",
            AuthMsg::TakeoverQuestion,
            vec![E::TakeoverQuestion],
        ),
        auth(
            "auth:takeover_failed",
            AuthMsg::TakeoverFailed,
            vec![E::TakeoverFailed],
        ),
        auth("auth:taken_over", AuthMsg::TakenOver, vec![E::TakenOver]),
        auth("auth:no_password", AuthMsg::NoPassword, vec![E::NoPassword]),
        // the menus
        msg("bbs_menu", Msg::BbsMenu, vec![E::MainMenu]),
        msg("mud_menu_prompt", Msg::MudMenuPrompt, vec![E::MudMenu]),
        // combat
        msg("combat_engaged", Msg::CombatEngaged, vec![E::CombatEngaged]),
        msg(
            "combat_engaged_split",
            Msg::CombatEngagedSplit,
            vec![E::CombatEngaged],
        ),
        msg("combat_off", Msg::CombatOff, vec![E::CombatOff]),
        msg(
            "combat_moves_to_attack_mon",
            Msg::CombatMovesToAttackMon {
                who: s("Raijin"),
                mon: s("small kobold"),
            },
            vec![E::MovesToAttack {
                who: s("Raijin"),
                target: s("small kobold"),
            }],
        ),
        msg(
            "cast_moves_to_attack",
            Msg::CastMovesToAttack {
                who: s("Raijin"),
                target: s("Bob"),
            },
            vec![E::MovesToAttack {
                who: s("Raijin"),
                target: s("Bob"),
            }],
        ),
        msg(
            "combat_moves_to_attack_other",
            Msg::CombatMovesToAttackOther {
                who: s("Raijin"),
                target: s("Bob"),
            },
            vec![E::MovesToAttack {
                who: s("Raijin"),
                target: s("Bob"),
            }],
        ),
        msg(
            "cast_moves_to_cast",
            Msg::CastMovesToCast {
                who: s("Ermias"),
                spell: s("magic missile"),
                target: s("small kobold"),
            },
            vec![E::MovesToCast {
                who: s("Ermias"),
                spell: s("magic missile"),
                target: s("small kobold"),
            }],
        ),
        msg(
            "cast_attacks_room",
            Msg::CastAttacksRoom { who: s("Ermias") },
            vec![E::AttacksRoom { who: s("Ermias") }],
        ),
        msg(
            "combat_moves_to_attack_you",
            Msg::CombatMovesToAttackYou { who: s("Bob") },
            vec![E::AttacksYou { who: s("Bob") }],
        ),
        msg(
            "cast_moves_to_attack_you",
            Msg::CastMovesToAttackYou { who: s("Bob") },
            vec![E::AttacksYou { who: s("Bob") }],
        ),
        msg(
            "cast_no_effect_on",
            Msg::CastNoEffectOn {
                target: s("acid slime"),
            },
            vec![E::SpellNoEffect {
                target: s("acid slime"),
            }],
        ),
        msg(
            "combat_no_effect_weapon",
            Msg::CombatNoEffectWeapon,
            vec![E::WeaponNoEffect],
        ),
        msg(
            "exp_gain",
            Msg::ExpGain { exp: 1250 },
            vec![E::ExpGain { exp: 1250 }],
        ),
        msg("exp_capped", Msg::ExpCapped, vec![E::ExpCapped]),
        // giving coins (#98, design §15.4)
        // coins on the floor (#102)
        msg(
            "room_items",
            Msg::RoomItems {
                items: s("9 copper farthings, torch"),
            },
            vec![E::RoomItems {
                items: vec![s("9 copper farthings"), s("torch")],
            }],
        ),
        msg(
            "picked_up_coins",
            Msg::PickedUpCoins {
                amount: s("9"),
                coin: s("copper farthings"),
            },
            vec![E::PickedUpCoins {
                amount: 9,
                coin: s("copper farthings"),
            }],
        ),
        msg(
            "get_no_any",
            Msg::GetNoAny {
                coin: s("gold crowns"),
            },
            vec![E::GetNoAny {
                coin: s("gold crowns"),
            }],
        ),
        // the spells sheet (#10)
        msg(
            "spells_header",
            Msg::SpellsHeader { what: s("spells") },
            vec![E::SpellsHeader { what: s("spells") }],
        ),
        msg(
            "spell_row",
            Msg::SpellRow {
                level: s("  1"),
                mana: s("2   "),
                short: s("mmis"),
                name: s("magic missile                 "),
            },
            vec![E::SpellRow {
                level: 1,
                mana: 2,
                short: s("mmis"),
                name: s("magic missile"),
            }],
        ),
        msg(
            "spells_none",
            Msg::SpellsNone { what: s("spells") },
            vec![E::SpellsNone { what: s("spells") }],
        ),
        // the banker's shopping (#100)
        msg(
            "shop_row",
            Msg::ShopRow {
                name: s("padded vest                  "),
                qty: s("31      "),
                price: s("   12 gold crowns"),
                flag: s(""),
            },
            vec![E::ShopRow {
                name: s("padded vest"),
                price: Some(12),
                coin: Some(s("gold")),
                flag: None,
            }],
        ),
        msg(
            "shop_row",
            Msg::ShopRow {
                name: s("quarterstaff                 "),
                qty: s("31      "),
                price: s("    Free"),
                flag: s(" (You can't use)"),
            },
            vec![E::ShopRow {
                name: s("quarterstaff"),
                price: None,
                coin: None,
                flag: Some(s("You can't use")),
            }],
        ),
        msg(
            "gave_item",
            Msg::GaveItem {
                item: s("padded vest"),
                who: s("Kaelen"),
            },
            vec![E::GaveItem {
                item: s("padded vest"),
                who: s("Kaelen"),
            }],
        ),
        msg(
            "got_item",
            Msg::GotItem {
                who: s("Ermias"),
                item: s("club"),
            },
            vec![E::GotItem {
                who: s("Ermias"),
                item: s("club"),
            }],
        ),
        msg(
            "cannot_accept",
            Msg::CannotAccept { who: s("Kaelen") },
            vec![E::CannotAccept { who: s("Kaelen") }],
        ),
        msg("give_forbidden", Msg::GiveForbidden, vec![E::GiveForbidden]),
        msg(
            "shop_sold",
            Msg::ShopSold {
                item: s("club"),
                n: 2,
                coin: s("copper farthings"),
            },
            vec![E::Sold {
                item: s("club"),
                n: 2,
            }],
        ),
        msg(
            "shop_cannot_sell",
            Msg::ShopCannotSell { item: s("club") },
            vec![E::SellRefused {
                text: s("You cannot sell club here."),
            }],
        ),
        msg(
            "shop_dont_have",
            Msg::ShopDontHave { item: s("club") },
            vec![E::SellRefused {
                text: s("You don't have club to sell!"),
            }],
        ),
        msg(
            "shop_may_not_sell",
            Msg::ShopMayNotSell,
            vec![E::SellRefused {
                text: s("You may not sell that item!"),
            }],
        ),
        msg(
            "shop_gang_no_sell",
            Msg::ShopGangNoSell,
            vec![E::SellRefused {
                text: s("You may not sell items to a gang shop."),
            }],
        ),
        // banks (#99)
        msg(
            "bank_deposit",
            Msg::BankDeposit {
                coins: s(" 5 gold crowns, 3 silver nobles"),
            },
            vec![E::Deposited {
                coins: s("5 gold crowns, 3 silver nobles"),
            }],
        ),
        msg(
            "bank_deposit_refused",
            Msg::BankDepositRefused,
            vec![E::DepositRefused],
        ),
        msg("bank_not_deposit", Msg::BankNotDeposit, vec![E::NotInBank]),
        msg(
            "bank_balance",
            Msg::BankBalance {
                bank: s("Bank of Godfrey"),
                num: 8,
                copper: 120_523,
                copper_name: s("copper farthings"),
                gold: s("1,205.23"),
                gold_name: s("gold crowns"),
            },
            vec![E::BankBalance { copper: 120_523 }],
        ),
        msg(
            "gave_coins",
            Msg::GaveCoins {
                who: s("Bob"),
                amount: s("10"),
                coin: s("copper"),
            },
            vec![E::GaveCoins {
                who: s("Bob"),
                amount: 10,
                coin: s("copper"),
            }],
        ),
        msg(
            "got_coins",
            Msg::GotCoins {
                who: s("Alice"),
                amount: s("250"),
                coin: s("gold"),
            },
            vec![E::GotCoins {
                who: s("Alice"),
                amount: 250,
                coin: s("gold"),
            }],
        ),
        msg(
            "refuses_offer",
            Msg::RefusesOffer { who: s("Bob") },
            vec![E::RefusesOffer { who: s("Bob") }],
        ),
        msg(
            "refuses_offer_plain",
            Msg::RefusesOfferPlain { who: s("Bob") },
            vec![E::RefusesOffer { who: s("Bob") }],
        ),
        msg("give_to_what", Msg::GiveToWhat, vec![E::GiveToWhat]),
        msg(
            "monster_left_up",
            Msg::MonsterLeftUp {
                mon: s("giant rat"),
            },
            vec![E::Left {
                who: s("giant rat"),
            }],
        ),
        msg(
            "monster_left_down",
            Msg::MonsterLeftDown {
                mon: s("giant rat"),
            },
            vec![E::Left {
                who: s("giant rat"),
            }],
        ),
        msg(
            "monster_left_dir",
            Msg::MonsterLeftDir {
                mon: s("acid slime"),
                dir: s("north"),
            },
            vec![E::Left {
                who: s("acid slime"),
            }],
        ),
        msg(
            "room_also_here",
            Msg::RoomAlsoHere {
                who: s("Raijin, small kobold, giant rat"),
            },
            vec![E::AlsoHere {
                names: vec![s("Raijin"), s("small kobold"), s("giant rat")],
            }],
        ),
        // the fork's stealth casters (design/stealth-casters.md)
        msg(
            "spell_backstab_lead_in",
            Msg::SpellBackstabLeadIn {
                spell: s("magic missile"),
            },
            vec![E::StrikeFromShadows {
                spell: s("magic missile"),
            }],
        ),
        msg(
            "spell_backstab_lead_in_room",
            Msg::SpellBackstabLeadInRoom {
                who: s("Ermias"),
                spell: s("godstrike"),
            },
            vec![E::StrikesFromShadows {
                who: s("Ermias"),
                spell: s("godstrike"),
            }],
        ),
        msg(
            "spell_backstab_spotted",
            Msg::SpellBackstabSpotted,
            vec![E::SpottedCasting],
        ),
        // leaving the realm
        msg("exit_meditate", Msg::ExitMeditate, vec![E::ExitStarted]),
        msg(
            "exit_interrupted",
            Msg::ExitInterrupted,
            vec![E::ExitInterrupted],
        ),
        msg("exit_waiting", Msg::ExitWaiting, vec![E::ExitWaiting]),
        msg("exit_wounded", Msg::ExitWounded, vec![E::MortallyWounded]),
        msg(
            "mortally_wounded",
            Msg::MortallyWounded,
            vec![E::MortallyWounded],
        ),
        // telepaths and pacing
        msg(
            "telepath",
            Msg::Telepath {
                who: s("Raijin"),
                text: s("@health"),
            },
            vec![E::Telepath {
                who: s("Raijin"),
                text: s("@health"),
            }],
        ),
        msg(
            "gang_paths",
            Msg::GangPaths {
                who: s("Raijin"),
                msg: s("@wait"),
            },
            vec![E::Gangpath {
                who: s("Raijin"),
                text: s("@wait"),
            }],
        ),
        msg(
            "telepath_sent",
            Msg::TelepathSent { who: s("Raijin") },
            vec![E::TelepathSent { who: s("Raijin") }],
        ),
        msg(
            "telepath_not_sent",
            Msg::TelepathNotSent,
            vec![E::TelepathNotSent],
        ),
        msg("user_unknown", Msg::UserUnknown, vec![E::UserUnknown]),
        msg("too_fast", Msg::TooFast, vec![E::TooFast]),
        msg("slow_down", Msg::SlowDown, vec![E::SlowDown]),
        // party
        msg(
            "invited_you_follow",
            Msg::InvitedYouFollow {
                who: s("Raijin"),
                whom: s("him"),
            },
            vec![E::InvitedYouFollow { who: s("Raijin") }],
        ),
        msg(
            "you_invited_follow",
            Msg::YouInvitedFollow { who: s("Ermias") },
            vec![E::YouInvitedFollow { who: s("Ermias") }],
        ),
        msg(
            "now_following",
            Msg::NowFollowing { who: s("Raijin") },
            vec![E::NowFollowing { who: s("Raijin") }],
        ),
        msg(
            "started_follow",
            Msg::StartedFollow { who: s("Ermias") },
            vec![E::StartedFollow { who: s("Ermias") }],
        ),
        msg(
            "no_longer_following",
            Msg::NoLongerFollowing { who: s("Raijin") },
            vec![E::NoLongerFollowing { who: s("Raijin") }],
        ),
        msg(
            "follower_removed",
            Msg::FollowerRemoved { who: s("Ermias") },
            vec![E::FollowerRemoved { who: s("Ermias") }],
        ),
        msg("invite_first", Msg::InviteFirst, vec![E::InviteFirst]),
        msg("follow_nothing", Msg::FollowNothing, vec![E::FollowNothing]),
        msg(
            "gang_not_here",
            Msg::GangNotHere { who: s("Raijin") },
            vec![E::NotHere { who: s("Raijin") }],
        ),
        msg(
            "gang_invite_forgotten",
            Msg::GangInviteForgotten { who: s("Ermias") },
            vec![E::CannotInvite { who: s("Ermias") }],
        ),
        msg("party_header", Msg::PartyHeader, vec![E::PartyHeader]),
        msg(
            "party_following",
            Msg::PartyFollowing { who: s("Raijin") },
            vec![E::PartyFollowing { who: s("Raijin") }],
        ),
        msg(
            "party_row",
            Msg::PartyRow {
                name: format!("{:<30}", "Ermias Vale"),
                class: format!("{:<12}", "(Assassin)"),
                mana: s(" [M: 45%]"),
                hp: s(" 85"),
                poison: s("P"),
                rest: s("R"),
                rank: s(" - Backrank"),
            },
            vec![E::PartyRow(PartyRow {
                name: s("Ermias Vale"),
                class: s("Assassin"),
                mp_pct: Some(45),
                hp_pct: 85,
                poisoned: true,
                rest: Rest::Resting,
                rank: Rank::Back,
            })],
        ),
        msg(
            "party_row",
            Msg::PartyRow {
                name: format!("{:<30}", "Bob Smith"),
                class: format!("{:<12}", "(Warrior)"),
                mana: " ".repeat(9),
                hp: s("100"),
                poison: s(" "),
                rest: s(" "),
                rank: s(" - Frontrank"),
            },
            vec![E::PartyRow(PartyRow {
                name: s("Bob Smith"),
                class: s("Warrior"),
                mp_pct: None,
                hp_pct: 100,
                poisoned: false,
                rest: Rest::Standing,
                rank: Rank::Front,
            })],
        ),
        msg(
            "party_row_invited",
            Msg::PartyRowInvited {
                name: format!("{:<30}", "Bob Smith"),
                class: format!("{:<12}", "(Warrior)"),
            },
            vec![E::PartyRowInvited {
                name: s("Bob Smith"),
                class: s("Warrior"),
            }],
        ),
        msg("party_none", Msg::PartyNone, vec![E::PartyNone]),
        // where and how far
        msg(
            "fork_text",
            Msg::ForkText { text: s("1/206") },
            vec![E::RoomKey { map: 1, room: 206 }],
        ),
        msg(
            "exp_line",
            Msg::ExpLine {
                exp: s("346"),
                level: s("1"),
                left: s("1304"),
                need: s("1650"),
                pct: s("21"),
            },
            vec![E::ExpLine {
                exp: 346,
                level: 1,
                left: 1304,
                need: 1650,
                pct: 21,
            }],
        ),
        // moving: arriving, and the ways a move is refused
        msg(
            "room_exits",
            Msg::RoomExits {
                exits: s("north, up"),
            },
            vec![E::ObviousExits],
        ),
        msg("room_exits_none", Msg::RoomExitsNone, vec![E::ObviousExits]),
        msg(
            "exits_list",
            Msg::ExitsList {
                exits: s("south, down"),
            },
            vec![E::ObviousExits],
        ),
        msg("exits_list_none", Msg::ExitsListNone, vec![E::ObviousExits]),
        msg("no_exit", Msg::NoExit, vec![E::NoExit]),
        msg("no_exit_clr", Msg::NoExitClr, vec![E::NoExit]),
        msg("door_closed", Msg::DoorClosed, vec![E::DoorClosed]),
        msg(
            "door_closed_locked",
            Msg::DoorClosedLocked,
            vec![E::DoorClosed],
        ),
        msg("gate_closed", Msg::GateClosed, vec![E::DoorClosed]),
        msg(
            "gate_closed_locked",
            Msg::GateClosedLocked,
            vec![E::DoorClosed],
        ),
        msg("exit_key_closed", Msg::ExitKeyClosed, vec![E::DoorClosed]),
        msg(
            "door_now_open",
            Msg::DoorNowOpen { what: s("door") },
            vec![E::DoorOpened],
        ),
        msg(
            "door_was_open",
            Msg::DoorWasOpen { what: s("gate") },
            vec![E::DoorOpened],
        ),
        msg(
            "door_is_locked",
            Msg::DoorIsLocked { what: s("door") },
            vec![E::DoorLocked],
        ),
        msg(
            "bash_ok",
            Msg::BashOk { what: s("door") },
            vec![E::BashedOpen],
        ),
        msg("bash_fail", Msg::BashFail, vec![E::BashFailed]),
        msg(
            "exit_level_low",
            Msg::ExitLevelLow,
            vec![E::ExitRefused {
                text: s("You have not progressed far enough to go through this exit!"),
            }],
        ),
        msg(
            "exit_level_high",
            Msg::ExitLevelHigh,
            vec![E::ExitRefused {
                text: s("You have progressed too far to go through this exit!"),
            }],
        ),
        msg(
            "exit_forbidden",
            Msg::ExitForbidden,
            vec![E::ExitRefused {
                text: s("You may not go through this exit!"),
            }],
        ),
        msg(
            "exit_timed_closed",
            Msg::ExitTimedClosed,
            vec![E::ExitRefused {
                text: s("You may not pass through that exit at this point in time."),
            }],
        ),
        msg(
            "exit_need_spell",
            Msg::ExitNeedSpell,
            vec![E::ExitRefused {
                text: s("You need to cast a spell to go that way!"),
            }],
        ),
        msg(
            "exit_need_item",
            Msg::ExitNeedItem,
            vec![E::ExitRefused {
                text: s("You do not have the appropriate item to go that direction!"),
            }],
        ),
        // shops and gear (#55)
        msg(
            "shop_bought",
            Msg::ShopBought {
                item: s("club"),
                coins: s(" 12 copper farthings"),
            },
            vec![E::Bought { item: s("club") }],
        ),
        msg(
            "shop_cannot_afford",
            Msg::ShopCannotAfford { item: s("club") },
            vec![E::CannotAfford { item: s("club") }],
        ),
        msg(
            "shop_unknown",
            Msg::ShopUnknown { item: s("spork") },
            vec![E::BuyRefused {
                text: s("spork is not a known item."),
            }],
        ),
        msg(
            "shop_cannot_buy",
            Msg::ShopCannotBuy { item: s("club") },
            vec![E::BuyRefused {
                text: s("You cannot buy club here!"),
            }],
        ),
        msg(
            "carry_too_much",
            Msg::CarryTooMuch,
            vec![E::BuyRefused {
                text: s("You cannot carry that much!"),
            }],
        ),
        msg(
            "wield_ok",
            Msg::WieldOk { item: s("club") },
            vec![E::Equipped { item: s("club") }],
        ),
        msg(
            "wear_ok",
            Msg::WearOk {
                item: s("padded vest"),
            },
            vec![E::Equipped {
                item: s("padded vest"),
            }],
        ),
        msg(
            "wear_no_room",
            Msg::WearNoRoom,
            vec![E::EquipRefused {
                text: s("You have no more room to wear that item!"),
            }],
        ),
        msg(
            "wear_forbidden",
            Msg::WearForbidden,
            vec![E::EquipRefused {
                text: s("You may not wear that item!"),
            }],
        ),
        msg(
            "weapon_forbidden",
            Msg::WeaponForbidden,
            vec![E::EquipRefused {
                text: s("You may not use that weapon."),
            }],
        ),
        msg(
            "wear_not_have_any",
            Msg::WearNotHaveAny { name: s("club") },
            vec![E::EquipRefused {
                text: s("You do not have any club."),
            }],
        ),
        msg(
            "light_ok",
            Msg::LightOk { item: s("torch") },
            vec![E::Equipped { item: s("torch") }],
        ),
        msg(
            "light_forbidden",
            Msg::LightForbidden,
            vec![E::EquipRefused {
                text: s("You may not light that item!"),
            }],
        ),
        msg(
            "already_lit",
            Msg::AlreadyLit,
            vec![E::EquipRefused {
                text: s("You already have something lit!"),
            }],
        ),
        msg(
            "cannot_light",
            Msg::CannotLight {
                item: s("padded vest"),
            },
            vec![E::EquipRefused {
                text: s("You cannot light padded vest!"),
            }],
        ),
        msg(
            "light_recharge",
            Msg::LightRecharge,
            vec![E::EquipRefused {
                text: s("You must recharge that before you may light it again."),
            }],
        ),
        msg(
            "inv_carrying",
            Msg::InvCarrying {
                items: s("club (Weapon Hand), padded vest"),
            },
            vec![E::Carrying {
                items: s("club (Weapon Hand), padded vest"),
            }],
        ),
        msg(
            "inv_carrying_nothing",
            Msg::InvCarryingNothing,
            vec![E::CarryingNothing],
        ),
        msg(
            "inv_keys_list",
            Msg::InvKeysList {
                keys: s(" brass key"),
            },
            vec![E::KeysLine],
        ),
        msg("keys_none", Msg::KeysNone, vec![E::KeysLine]),
        msg(
            "inv_wealth",
            Msg::InvWealth {
                copper: 1234,
                name: s("copper farthings"),
            },
            vec![E::Wealth { copper: 1234 }],
        ),
        msg(
            "inv_encumbrance",
            Msg::InvEncumbrance {
                cur: s("520"),
                max: s("3792"),
                colour: s("\u{1b}[37m"),
                level: s("None"),
                pct: 13,
            },
            vec![E::Encumbrance {
                cur: 520,
                max: 3792,
                level: s("None"),
                pct: 13,
            }],
        ),
        // the status display, `st` (#10)
        msg(
            "st_name",
            Msg::StName {
                name: s("Kasimir Drakemoor            "),
                lives: s("    9"),
                cp: s("12   "),
            },
            vec![E::StName {
                name: s("Kasimir Drakemoor"),
                lives: 9,
                cp: 12,
            }],
        ),
        msg(
            "st_race",
            Msg::StRace {
                race: s("Kang       "),
                exp: s("1712           "),
                perception: s("   33"),
            },
            vec![E::StRace {
                race: s("Kang"),
                exp: 1712,
                perception: 33,
            }],
        ),
        msg(
            "st_class",
            Msg::StClass {
                class: s("Witchunter"),
                level: s("2    "),
                stealth: s("    0"),
            },
            vec![E::StClass {
                class: s("Witchunter"),
                level: 2,
                stealth: 0,
            }],
        ),
        msg(
            "st_hits",
            Msg::StHits {
                hp: s("   48"),
                maxhp: s("56   "),
                ac: s(" 19"),
                dr: s("1 "),
                thievery: s("    0"),
            },
            vec![E::StHits {
                hp: 48,
                max_hp: 56,
                ac: 19,
                dr: 1,
                thievery: 0,
            }],
        ),
        msg(
            "st_mana",
            Msg::StMana {
                mark: s("\u{1b}[1;31m*\u{1b}[0;36m"),
                mana: s("   9"),
                maxmana: s("9    "),
                spellcast: s("40   "),
                traps: s("    0"),
            },
            vec![E::StMagic {
                kind: s("Mana"),
                marked: true,
                mp: 9,
                max_mp: 9,
                spellcasting: Some(40),
                traps: 0,
            }],
        ),
        msg(
            "st_kai",
            Msg::StKai {
                mark: s("\u{1b}[36m "),
                mana: s("   3"),
                maxmana: s("3    "),
                traps: s("    0"),
            },
            vec![E::StMagic {
                kind: s("Kai"),
                marked: false,
                mp: 3,
                max_mp: 3,
                spellcasting: None,
                traps: 0,
            }],
        ),
        msg(
            "st_traps",
            Msg::StTraps { traps: s("    7") },
            vec![E::StTraps { traps: 7 }],
        ),
        msg(
            "st_picklocks",
            Msg::StPicklocks {
                picklocks: s("   12"),
            },
            vec![E::StPicklocks { picklocks: 12 }],
        ),
        msg(
            "st_str",
            Msg::StStr {
                mark1: s("\u{1b}[36m "),
                stat1: s("79   "),
                mark2: s("\u{1b}[1;31m*\u{1b}[0;36m"),
                stat2: s("42   "),
                stat3: s("    0"),
            },
            vec![E::StStrength {
                strength: 79,
                strength_marked: false,
                agility: 42,
                agility_marked: true,
                tracking: 0,
            }],
        ),
        msg(
            "st_int",
            Msg::StInt {
                mark1: s("\u{1b}[36m "),
                stat1: s("40   "),
                mark2: s("\u{1b}[36m "),
                stat2: s("64   "),
                stat3: s("    0"),
            },
            vec![E::StIntellect {
                intellect: 40,
                intellect_marked: false,
                health: 64,
                health_marked: false,
                martial_arts: 0,
            }],
        ),
        msg(
            "st_wil",
            Msg::StWil {
                mark1: s("\u{1b}[36m "),
                stat1: s("40   "),
                mark2: s("\u{1b}[1;31m*\u{1b}[0;36m"),
                stat2: s("30   "),
                stat3: s("   30"),
            },
            vec![E::StWillpower {
                willpower: 40,
                willpower_marked: false,
                charm: 30,
                charm_marked: true,
                magic_res: 30,
            }],
        ),
        msg("st_poisoned", Msg::StPoisoned, vec![E::StPoisoned]),
        // training (#56)
        msg(
            "trained",
            Msg::Trained {
                paid: s(" 5 silver nobles"),
                level: 2,
            },
            vec![E::Trained { level: 2 }],
        ),
        msg(
            "trained",
            Msg::Trained {
                paid: s(" nothing"),
                level: 12,
            },
            vec![E::Trained { level: 12 }],
        ),
        msg("train_no_exp", Msg::TrainNoExp, vec![E::TrainNoExp]),
        msg("train_no_money", Msg::TrainNoMoney, vec![E::TrainNoMoney]),
        msg(
            "train_wrong_room",
            Msg::TrainWrongRoom,
            vec![E::TrainRefused {
                text: s("You must be in an appropriate training room to train!"),
            }],
        ),
        msg(
            "train_wrong_class",
            Msg::TrainWrongClass,
            vec![E::TrainRefused {
                text: s("This shop is not suitable for your training."),
            }],
        ),
        msg(
            "train_too_low",
            Msg::TrainTooLow,
            vec![E::TrainRefused {
                text: s("You have not progressed far enough to use the training provided here."),
            }],
        ),
        msg(
            "train_too_high",
            Msg::TrainTooHigh,
            vec![E::TrainRefused {
                text: s("You have progressed too far to use the training provided here."),
            }],
        ),
        msg(
            "train_tournament",
            Msg::TrainTournament,
            vec![E::TrainRefused {
                text: s("You may not do any training while in tournament mode!"),
            }],
        ),
        // the statline, as PROFILE shows it
        msg(
            "profile_statline",
            Msg::ProfileStatline { mode: s("Full") },
            vec![E::ProfileStatline { mode: s("Full") }],
        ),
        msg(
            "profile_statline",
            Msg::ProfileStatline {
                mode: s("[HP=%h/%H,MA=%m/%M]:%r"),
            },
            vec![E::ProfileStatline {
                mode: s("[HP=%h/%H,MA=%m/%M]:%r"),
            }],
        ),
        // resting
        msg("rest_start", Msg::RestStart, vec![E::RestStarted]),
        msg("meditate_start", Msg::MeditateStart, vec![E::RestStarted]),
        msg("rest_sick", Msg::RestSick, vec![E::TooSick]),
        msg("meditate_sick", Msg::MeditateSick, vec![E::TooSick]),
        msg(
            "meditate_useless",
            Msg::MeditateUseless,
            vec![E::MeditateUseless],
        ),
        msg("poison_tick", Msg::PoisonTick, vec![E::PoisonTick]),
    ]
}

#[test]
fn every_pattern_reads_its_catalogue_entry_as_silvermere_renders_it() {
    for (key, renderings, want) in cases() {
        for (palette, bytes) in renderings.iter().enumerate() {
            assert_eq!(
                events(bytes),
                want,
                "{key}, rendering {palette}: {:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}

#[test]
fn every_pattern_key_is_a_real_catalogue_entry() {
    for key in pattern_keys() {
        if key.starts_with("auth:") {
            continue; // checked by building the AuthMsg in cases()
        }
        assert!(
            CATALOGUE_TOML.contains(&format!("[messages.{key}]")),
            "{key} isn't in silvermere's catalogue"
        );
    }
}

#[test]
fn every_pattern_key_has_a_case_here() {
    let tested: BTreeSet<&str> = cases().iter().map(|(k, _, _)| *k).collect();
    let keys: BTreeSet<&str> = pattern_keys().into_iter().collect();
    let untested: Vec<_> = keys.difference(&tested).collect();
    let unknown: Vec<_> = tested.difference(&keys).collect();
    assert!(
        untested.is_empty(),
        "patterns with no catalogue case: {untested:?}"
    );
    assert!(
        unknown.is_empty(),
        "cases for keys no pattern names: {unknown:?}"
    );
}

#[test]
fn ordinary_text_is_no_event() {
    assert_eq!(
        classify("You notice a small kobold lurking in the shadows."),
        None
    );
    assert_eq!(classify(""), None);
}
