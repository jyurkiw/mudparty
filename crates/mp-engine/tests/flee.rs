//! The low-HP escape (#16): below `flee_below` while under attack, the bot steps out of the
//! room. silvermere has no flee command; walking out breaks combat off. The way it came is
//! the first choice, then each obvious exit in turn when a step doesn't take it out.

use std::time::{Duration, Instant};

use mp_config::Amount;
use mp_engine::Flee;
use mp_parse::{Rest, Vitals};

fn hp(n: i32) -> Vitals {
    Vitals {
        hp: n,
        max_hp: Some(100),
        mp: None,
        max_mp: None,
        rest: Rest::Standing,
    }
}

const HERE: (u32, u32) = (1, 2150);
const UP: u8 = 8;
const NORTH: u8 = 0;

fn flee() -> Flee {
    Flee::new(Amount::Percent(25), Duration::from_secs(3))
}

#[test]
fn nothing_above_the_line_or_out_of_a_fight() {
    let t = Instant::now();
    let mut f = flee();
    assert_eq!(
        f.next(Some(&hp(60)), true, Some(HERE), None, &[NORTH, UP], t),
        None
    );
    assert_eq!(
        f.next(Some(&hp(10)), false, Some(HERE), None, &[NORTH, UP], t),
        None
    );
    assert!(!f.low(Some(&hp(60))));
    assert!(f.low(Some(&hp(20))));
}

#[test]
fn below_the_line_under_attack_it_steps_out_the_way_it_came() {
    let t = Instant::now();
    let mut f = flee();
    assert_eq!(
        f.next(Some(&hp(20)), true, Some(HERE), Some(UP), &[NORTH, UP], t)
            .as_deref(),
        Some("up")
    );
}

#[test]
fn not_knowing_the_way_it_came_it_tries_each_exit_in_turn() {
    let t = Instant::now();
    let mut f = flee();
    assert_eq!(
        f.next(Some(&hp(20)), true, Some(HERE), None, &[NORTH, UP], t)
            .as_deref(),
        Some("north")
    );
    // Still here a moment later: wait for the step's answer.
    assert_eq!(
        f.next(
            Some(&hp(20)),
            true,
            Some(HERE),
            None,
            &[NORTH, UP],
            t + Duration::from_secs(1)
        ),
        None
    );
    // Still here after the retry time (a closed door, say): the next exit.
    assert_eq!(
        f.next(
            Some(&hp(20)),
            true,
            Some(HERE),
            None,
            &[NORTH, UP],
            t + Duration::from_secs(4)
        )
        .as_deref(),
        Some("up")
    );
}

#[test]
fn in_a_new_room_and_still_attacked_it_goes_on() {
    let t = Instant::now();
    let mut f = flee();
    f.next(Some(&hp(20)), true, Some(HERE), None, &[NORTH, UP], t);
    // Out, but the monster followed: on again at once from the new room, through its first
    // exit (the way back would lead to where the fight was).
    assert_eq!(
        f.next(
            Some(&hp(15)),
            true,
            Some((1, 2146)),
            None,
            &[1, 2, 9],
            t + Duration::from_millis(500)
        )
        .as_deref(),
        Some("south")
    );
}
