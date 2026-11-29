//! Bank runs (#99, design §15.5). The banker, in a bank room, deposits everything above
//! `banker_keeps`. Its purse then has room again, so the members give it the coins they hold
//! (#98's giving, which needs no word from here: the banker's sheet shows the room). Once
//! the giving goes quiet it deposits again, and so on until a round brings nothing in. Then
//! `bankbook`, for the panel's banked total.
//!
//! The game's rules (silvermere `commands/bank.rs`): `deposit <copper>`, nine digits at most;
//! the purse pays it making change, and is changed up into the fewest coins afterwards. A
//! deposit the purse can't pay shows nothing. `You deposit <coins>.` is what went, `The bank
//! cannot accept your deposit at this time.` a balance past the bank's limit, and `You cannot
//! DEPOSIT if you are not in a bank!` the wrong room. `bankbook` in a bank shows that bank's
//! balance, `On deposit: <copper> ...`.

use std::time::{Duration, Instant};

use mp_parse::{Event, Item};

use crate::sheet::Coins;

/// The most one `deposit` takes: the game reads nine digits.
const MOST: u64 = 999_999_999;

#[derive(Debug, Clone)]
pub struct BankSettings {
    /// How long without coins coming in before the banker deposits again, or ends the run.
    pub quiet: Duration,
    /// How long a deposit or the bankbook may go unanswered.
    pub retry: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// The purse wants reading before the next deposit.
    Purse,
    /// The purse is read: deposit what's above the keep.
    Deposit,
    /// A deposit sent, at this time.
    Depositing(Instant),
    /// Waiting for the members' giving to go quiet: since this time, coins come or not.
    Giving {
        since: Instant,
        came: bool,
    },
    /// The bankbook to send.
    Book,
    /// `bankbook` sent, at this time.
    Booking(Instant),
}

/// The banker's bank run.
#[derive(Debug)]
pub struct BankRun {
    set: BankSettings,
    phase: Phase,
    keeps: u64,
    /// The purse as last read, and whether it was read since coins last moved.
    purse: Option<Coins>,
    fresh: bool,
    inventory_due: bool,
    deposits: u32,
    balance: Option<u64>,
}

impl BankRun {
    pub fn new(set: BankSettings) -> Self {
        Self {
            set,
            phase: Phase::Idle,
            keeps: 0,
            purse: None,
            fresh: false,
            inventory_due: false,
            deposits: 0,
            balance: None,
        }
    }

    /// Starts a run keeping `keeps` copper in the purse; a run under way goes on as it was.
    pub fn start(&mut self, keeps: u64, _now: Instant) {
        if self.running() {
            return;
        }
        self.keeps = keeps;
        self.deposits = 0;
        self.read_purse();
    }

    pub fn running(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// What the last bankbook showed on deposit, in copper.
    pub fn balance(&self) -> Option<u64> {
        self.balance
    }

    /// Whether the inventory wants reading, once.
    pub fn take_inventory_due(&mut self) -> bool {
        std::mem::take(&mut self.inventory_due)
    }

    fn read_purse(&mut self) {
        self.fresh = false;
        self.inventory_due = true;
        self.phase = Phase::Purse;
    }

    /// The inventory as the game showed it.
    pub fn on_inventory(&mut self, coins: &Coins, _now: Instant) {
        self.purse = Some(*coins);
        self.fresh = true;
        if self.phase == Phase::Purse {
            self.phase = Phase::Deposit;
        }
    }

    /// The next item the game sent; returns what's worth saying on the card.
    pub fn on_item(&mut self, item: &Item, now: Instant) -> Vec<String> {
        let Item::Event(e) = item else {
            return Vec::new();
        };
        match (e, self.phase) {
            (Event::GotCoins { .. }, Phase::Giving { .. }) => {
                self.fresh = false;
                self.phase = Phase::Giving {
                    since: now,
                    came: true,
                };
            }
            (Event::GotCoins { .. }, _) => self.fresh = false,
            (Event::Deposited { coins }, Phase::Depositing(_)) => {
                self.deposits += 1;
                // The purse is lighter: read it, so the server sees the banker's room and the
                // members give again.
                self.fresh = false;
                self.inventory_due = true;
                self.phase = Phase::Giving {
                    since: now,
                    came: false,
                };
                return vec![format!("deposited {coins}")];
            }
            (Event::DepositRefused, Phase::Depositing(_)) => {
                self.phase = Phase::Book;
                return vec!["the bank refused the deposit: its limit".into()];
            }
            (Event::NotInBank, Phase::Depositing(_)) => {
                self.phase = Phase::Idle;
                return vec!["bank run stopped: not in a bank".into()];
            }
            (Event::BankBalance { copper }, Phase::Booking(_)) => {
                let copper = u64::try_from(*copper).unwrap_or(0);
                self.balance = Some(copper);
                self.phase = Phase::Idle;
                let rounds = match self.deposits {
                    1 => "1 deposit".to_owned(),
                    n => format!("{n} deposits"),
                };
                return vec![format!(
                    "bank run done: {rounds}, {copper} copper on deposit"
                )];
            }
            _ => {}
        }
        Vec::new()
    }

    /// The next line to send, if any. `calm` is the session's word that nobody fights and
    /// the banker isn't resting or walking.
    pub fn next(&mut self, now: Instant, calm: bool) -> Option<String> {
        match self.phase {
            Phase::Idle | Phase::Purse => None,
            Phase::Deposit if !calm => None,
            Phase::Deposit => {
                let total = self.purse.map_or(0, |c| c.copper_value());
                let n = total.saturating_sub(self.keeps).min(MOST);
                if n == 0 {
                    // Nothing to put in yet: wait for the members.
                    self.phase = Phase::Giving {
                        since: now,
                        came: false,
                    };
                    return None;
                }
                self.phase = Phase::Depositing(now);
                Some(format!("deposit {n}"))
            }
            Phase::Depositing(at) => {
                // Silence: the purse couldn't pay what was asked, so it was out of date.
                if now.duration_since(at) >= self.set.retry {
                    self.read_purse();
                }
                None
            }
            Phase::Giving { since, came } => {
                if now.duration_since(since) < self.set.quiet {
                    return None;
                }
                if came {
                    self.read_purse();
                    return None;
                }
                self.phase = Phase::Book;
                self.next(now, calm)
            }
            Phase::Book if !calm => None,
            Phase::Book => {
                self.phase = Phase::Booking(now);
                Some("bankbook".into())
            }
            Phase::Booking(at) => {
                if now.duration_since(at) >= self.set.retry {
                    self.phase = Phase::Idle;
                }
                None
            }
        }
    }
}
