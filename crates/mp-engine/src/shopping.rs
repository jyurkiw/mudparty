//! The banker's shopping (#100, design §15.6). Prices go by the buyer's charm, so the party's
//! most charming member (its banker) buys for everyone. In a shop it reads the `list`, then
//! buys each wanted item the shop sells, cheapest first, and gives each to its owner (`give
//! <item> to <owner>`) when the owner is in the room. An owner not there has its item held
//! until they next share a room. The owner puts it on (the server tells it to).
//!
//! The game's rules (silvermere `display/shop.rs`, `commands/inventory.rs`): `list` rows
//! give each price as `<n> <coin name>` at the buyer's charm, or `Free`; `buy <item>` answers
//! `You just bought <item> for <coins>.` or `You cannot afford <item>.`; `give <item> to
//! <who>` answers `You just gave <item> to <who>.`, `<who> cannot accept your offer.` (it
//! can carry no more) or `Why would you want to give to that?` (not here).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use mp_parse::{Event, Item};

#[derive(Debug, Clone)]
pub struct ShopSettings {
    /// The banker's own first name: its own gear needs no give.
    pub name: String,
    /// How long a line may go unanswered.
    pub retry: Duration,
    /// While holding an item for an owner not seen here, how often to look (a bare Enter
    /// redraws the room, with its `Also here:`).
    pub look_every: Duration,
}

/// An item wanted, and whose gear it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Purchase {
    pub item: String,
    pub owner: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// `list` to send.
    List,
    /// `list` sent at this time; rows come until the prompt.
    Listing(Instant),
    /// Buying from the queue.
    Buying,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// `sell` sent at this time.
    Sell(String, Instant),
    /// `buy` sent at this time.
    Buy(Purchase, Instant),
    /// A give to send (none) or sent at this time.
    Give(Purchase, Option<Instant>),
}

/// The banker's shopping.
#[derive(Debug)]
pub struct Shopper {
    set: ShopSettings,
    phase: Phase,
    wants: Vec<Purchase>,
    /// The listed items' prices in copper, by name as listed.
    prices: BTreeMap<String, u64>,
    rows_seen: bool,
    queue: VecDeque<(Purchase, u64)>,
    step: Option<Step>,
    /// Bought, waiting for its owner.
    held: Vec<Purchase>,
    /// Given, or the banker's own: for the server, to have the owner put it on.
    handed: Vec<Purchase>,
    /// Who's in the room, lower case, as the last room display (and leavings since) showed.
    here: BTreeSet<String>,
    also_here_seen: bool,
    /// Owners who couldn't take a give: not tried again until the room is shown again.
    tried: BTreeSet<String>,
    /// When it last looked for an owner; none: look at once.
    last_look: Option<Instant>,
    /// Items to sell here, the members' given it to sell (#100); selling comes before
    /// buying, so the money is there.
    selling: VecDeque<String>,
    /// Sold, or refused: off the server's list, once asked.
    sold: Vec<String>,
}

impl Shopper {
    pub fn new(set: ShopSettings) -> Self {
        Self {
            set,
            phase: Phase::Idle,
            wants: Vec::new(),
            prices: BTreeMap::new(),
            rows_seen: false,
            queue: VecDeque::new(),
            step: None,
            held: Vec::new(),
            handed: Vec::new(),
            here: BTreeSet::new(),
            also_here_seen: false,
            tried: BTreeSet::new(),
            last_look: None,
            selling: VecDeque::new(),
            sold: Vec::new(),
        }
    }

    /// Starts shopping for `wants` here; shopping under way goes on as it was.
    pub fn start(&mut self, wants: Vec<Purchase>, _now: Instant) {
        // Only buying under way stops it; selling waiting is no matter.
        if self.phase != Phase::Idle || matches!(self.step, Some(Step::Buy(..))) {
            return;
        }
        // What's already bought and held isn't bought again.
        self.wants = wants
            .into_iter()
            .filter(|w| !self.held.contains(w))
            .collect();
        self.prices.clear();
        self.rows_seen = false;
        self.phase = Phase::List;
    }

    /// Items to sell here; what's already waiting to be sold isn't added twice.
    pub fn sell(&mut self, items: Vec<String>, _now: Instant) {
        for item in items {
            let waiting = self.selling.iter().any(|i| i.eq_ignore_ascii_case(&item))
                || matches!(&self.step, Some(Step::Sell(i, _)) if i.eq_ignore_ascii_case(&item));
            if !waiting {
                self.selling.push_back(item);
            }
        }
    }

    /// The items sold or refused since last asked, once.
    pub fn take_sold(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sold)
    }

    /// Selling, reading the list or buying.
    pub fn shopping(&self) -> bool {
        self.phase != Phase::Idle
            || !self.selling.is_empty()
            || matches!(self.step, Some(Step::Buy(..) | Step::Sell(..)))
    }

    /// The last list's prices in copper, by item.
    pub fn prices(&self) -> &BTreeMap<String, u64> {
        &self.prices
    }

    /// What's bought and waiting for its owner.
    pub fn held(&self) -> Vec<Purchase> {
        self.held.clone()
    }

    /// The items given (or the banker's own) since last asked, once.
    pub fn take_handed(&mut self) -> Vec<Purchase> {
        std::mem::take(&mut self.handed)
    }

    fn mine(&self, p: &Purchase) -> bool {
        p.owner.eq_ignore_ascii_case(&self.set.name)
    }

    fn is_here(&self, who: &str) -> bool {
        self.here.contains(&who.to_ascii_lowercase())
    }

    /// The next item the game sent; returns what's worth saying on the card.
    pub fn on_item(&mut self, item: &Item, now: Instant) -> Vec<String> {
        let e = match item {
            Item::Prompt(_) => {
                self.also_here_seen = false;
                if let Phase::Listing(_) = self.phase
                    && self.rows_seen
                {
                    self.order();
                }
                return Vec::new();
            }
            Item::Event(e) => e,
            _ => return Vec::new(),
        };
        match e {
            Event::AlsoHere { names } => {
                self.also_here_seen = true;
                self.here = names.iter().map(|n| n.to_ascii_lowercase()).collect();
                self.tried.clear();
            }
            Event::ObviousExits if !self.also_here_seen => self.here.clear(),
            Event::Left { who } => {
                self.here.remove(&who.to_ascii_lowercase());
            }
            Event::ShopRow {
                name, price, coin, ..
            } if matches!(self.phase, Phase::Listing(_)) => {
                self.rows_seen = true;
                let each = coin.as_deref().map_or(0, copper_each);
                let n = price.and_then(|p| u64::try_from(p).ok()).unwrap_or(0);
                self.prices.insert(name.clone(), n * each);
            }
            Event::Bought { .. } => {
                if let Some(Step::Buy(p, _)) = self.step.take() {
                    if self.mine(&p) {
                        self.handed.push(p);
                    } else if self.is_here(&p.owner) {
                        self.step = Some(Step::Give(p, None));
                    } else {
                        let note = format!("holding {} for {}", p.item, p.owner);
                        self.held.push(p);
                        self.last_look = None;
                        return vec![note];
                    }
                }
            }
            Event::CannotAfford { item } => {
                if let Some(Step::Buy(p, _)) = self.step.take() {
                    let price = self.price_of(&p.item).unwrap_or(0);
                    // Cheapest first: nothing dearer can be paid for either.
                    self.queue.clear();
                    self.phase = Phase::Idle;
                    return vec![format!(
                        "can't afford {item} for {}: {price} copper",
                        p.owner
                    )];
                }
            }
            Event::Sold { item, n } => {
                if let Some(Step::Sell(i, _)) = self.step.take() {
                    self.sold.push(i);
                }
                return vec![format!("sold {item} for {n} copper")];
            }
            Event::SellRefused { text } => {
                if let Some(Step::Sell(i, _)) = self.step.take() {
                    let note = format!("not selling {i}: {text}");
                    self.sold.push(i);
                    return vec![note];
                }
            }
            Event::BuyRefused { text } => {
                if let Some(Step::Buy(p, _)) = self.step.take() {
                    return vec![format!("not buying {} for {}: {text}", p.item, p.owner)];
                }
            }
            Event::GaveItem { item, who } => {
                if let Some(Step::Give(p, _)) = self.step.take() {
                    self.handed.push(p);
                }
                return vec![format!("gave {who} {item}")];
            }
            Event::CannotAccept { who } => {
                if let Some(Step::Give(p, _)) = self.step.take() {
                    self.tried.insert(who.to_ascii_lowercase());
                    let note = format!("{who} can't carry {}: holding it", p.item);
                    self.held.push(p);
                    return vec![note];
                }
            }
            Event::GiveToWhat => {
                if let Some(Step::Give(p, _)) = self.step.take() {
                    self.here.remove(&p.owner.to_ascii_lowercase());
                    let note = format!("{} isn't here: holding {}", p.owner, p.item);
                    self.held.push(p);
                    return vec![note];
                }
            }
            Event::GiveForbidden => {
                if let Some(Step::Give(p, _)) = self.step.take() {
                    return vec![format!("{} can't be given away", p.item)];
                }
            }
            _ => {}
        }
        let _ = now;
        Vec::new()
    }

    fn price_of(&self, item: &str) -> Option<u64> {
        self.prices
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(item))
            .map(|(_, p)| *p)
    }

    /// The list is read: the wants it sells, cheapest first.
    fn order(&mut self) {
        let wants = std::mem::take(&mut self.wants);
        let mut q: Vec<(Purchase, u64)> = wants
            .into_iter()
            .filter_map(|w| self.price_of(&w.item).map(|p| (w, p)))
            .collect();
        q.sort_by_key(|(_, p)| *p);
        self.queue = q.into();
        self.phase = Phase::Buying;
    }

    /// The next line to send, if any. `calm` is the session's word that nobody fights and
    /// the banker isn't resting or walking.
    pub fn next(&mut self, now: Instant, calm: bool) -> Option<String> {
        if !calm {
            return None;
        }
        // A line out: wait for its answer, or give it up.
        match &mut self.step {
            Some(Step::Give(p, at @ None)) => {
                *at = Some(now);
                return Some(format!("give {} to {}", p.item, p.owner));
            }
            Some(Step::Buy(_, at)) | Some(Step::Give(_, Some(at))) | Some(Step::Sell(_, at)) => {
                if now.duration_since(*at) < self.set.retry {
                    return None;
                }
                match self.step.take() {
                    Some(Step::Give(p, _)) => self.held.push(p),
                    Some(Step::Sell(i, _)) => self.sold.push(i),
                    _ => {}
                }
            }
            None => {}
        }
        // Selling first: the money is there for the buying.
        if let Some(item) = self.selling.pop_front() {
            let line = format!("sell {item}");
            self.step = Some(Step::Sell(item, now));
            return Some(line);
        }
        match self.phase {
            Phase::List => {
                self.phase = Phase::Listing(now);
                return Some("list".into());
            }
            Phase::Listing(at) => {
                if now.duration_since(at) >= self.set.retry {
                    // No rows came: the shop sells nothing, or this isn't a shop.
                    self.wants.clear();
                    self.phase = Phase::Idle;
                }
                return None;
            }
            Phase::Buying => match self.queue.pop_front() {
                Some((p, _)) => {
                    let line = format!("buy {}", p.item);
                    self.step = Some(Step::Buy(p, now));
                    return Some(line);
                }
                None => self.phase = Phase::Idle,
            },
            Phase::Idle => {}
        }
        // Held items, to owners now in the room.
        let Some(i) = self.held.iter().position(|p| {
            self.is_here(&p.owner) && !self.tried.contains(&p.owner.to_ascii_lowercase())
        }) else {
            // An owner not seen here: look now and then, in case it came in unseen.
            let unseen = self.held.iter().any(|p| !self.is_here(&p.owner));
            let due = self
                .last_look
                .is_none_or(|t| now.duration_since(t) >= self.set.look_every);
            if unseen && due {
                self.last_look = Some(now);
                return Some(String::new());
            }
            return None;
        };
        let p = self.held.remove(i);
        let line = format!("give {} to {}", p.item, p.owner);
        self.step = Some(Step::Give(p, Some(now)));
        Some(line)
    }
}

/// A coin's value in copper, by the first word of its name.
fn copper_each(coin: &str) -> u64 {
    match coin.to_ascii_lowercase().as_str() {
        "copper" => 1,
        "silver" => 10,
        "gold" => 100,
        "platinum" => 10_000,
        // The realm names its runic coin.
        _ => 1_000_000,
    }
}
