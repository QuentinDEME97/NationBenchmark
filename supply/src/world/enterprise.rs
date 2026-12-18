//! Companies founded by citizens. An entrepreneur spots an opportunity, puts in their
//! savings and a loan from the bank, and works there for the company's wage. They copy a
//! trade, or found one that nobody practises when customers want what it makes (see
//! trades.rs). They first look at its inputs: when one is neither for sale nor being
//! made, they found the trade that makes it instead, up the chain; when one is only
//! being made, they wait, or found anyway if they dare. A new company whose first goods
//! take time borrows enough to last until them (a farm until its first harvest, a
//! charcuterie until its pork and its first hams), and pays nothing back before.
//! Every evening the owner also takes a tenth of the spare money. A private company that
//! fails closes for good, and it passes to an heir when its owner dies.
//!
//! An owner whom the company cannot pay works on while their savings last; in need, they
//! leave it to look for a job. A company without owner (left, or whose owner died without
//! heir) waits a month for a buyer: an entrepreneur who spots its trade takes it over
//! instead of founding one. Without a buyer, it merges into the public company of its
//! trade if a law says so (`merges_into`), or stays open as a public company if a law
//! says so (`becomes: public`), or else it closes. All of this is behaviour, except the
//! merger and the nationalization, which are law.

use std::collections::HashSet;

use rand::{Rng, rngs::StdRng};

use super::economy::{Company, Factory, MIN_MARGIN, Recipe};
use super::genome::Trait;
use super::nation::Nation;
use super::people::{Citizen, SAVINGS_CUSHION_BREADS};
use super::trades::{new_trade_making, new_trades};
use crate::calendar::{DAYS_PER_YEAR, Day};
use crate::law::{EntityRef, Legislation};

/// An entrepreneur looks for an opportunity about once a year.
pub const LOOKS_PER_DAY: f64 = 1.0 / 365.0;
/// A new company starts with 100 breads of capital, or what it costs until its first
/// goods if more (a year for a farm): the founder's savings above their cushion, and a
/// loan from the bank for the rest.
pub const CAPITAL_BREADS: f64 = 100.0;
/// A newcomer sells 5 % cheaper than the cheapest company of its trade, to win customers.
pub const UNDERCUT: f64 = 0.95;
/// Every evening, the owner takes this share of the company's spare money.
pub const OWNER_SHARE: f64 = 0.1;
/// A company without owner waits a month for a buyer.
pub const TAKEOVER_DAYS: Day = 30;

/// What an entrepreneur looks at to choose a trade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    /// The trade whose companies earn the most each day
    Gain,
    /// The trade that sells furthest above its cost
    Margin,
    /// The trade whose customers left empty-handed today, or found no seller at all
    Shortage,
}

impl Signal {
    /// Half the time, the biggest gain. Otherwise the most daring aim at the biggest
    /// margin, and the least daring at the customers turned away: a margin with a chance
    /// of Daring / 2, a shortage with a chance of (1 - Daring) / 2.
    pub fn choose(daring: f64, rng: &mut StdRng) -> Signal {
        let draw: f64 = rng.random();
        if draw < 0.5 {
            Signal::Gain
        } else if draw < 0.5 + daring / 2.0 {
            Signal::Margin
        } else {
            Signal::Shortage
        }
    }
}

/// One trade as an entrepreneur sees it: its open companies and what they do today. A
/// trade nobody practises has no company: only its customers who found no seller.
pub struct Trade {
    /// What it makes
    pub item: u32,
    pub companies: Vec<usize>,
    /// What they earn each day, all together: (price - unit cost) × sales
    pub gain: f64,
    /// How far they sell above their cost: price / unit cost - 1
    pub margin: f64,
    /// What the customers turned away today would have paid, beyond what the batches in
    /// progress will bring each day (for a trade nobody practises, at the price a
    /// newcomer would ask)
    pub shortage: f64,
    /// In a trade nobody practises, what its customers want each day: a newcomer plans
    /// to make it (0 for a trade practised)
    pub wanted: f64,
}

/// Where an input stands for an entrepreneur.
#[derive(Debug, PartialEq)]
enum Supply {
    /// Someone has some for sale, or sold some today
    ForSale,
    /// Nobody has any, but someone is making some: the days until the first is ready
    Coming(Day),
    /// Nobody has any, and nobody is making any
    Missing,
}

impl Trade {
    fn value(&self, signal: Signal) -> f64 {
        match signal {
            Signal::Gain => self.gain,
            Signal::Margin => self.margin,
            Signal::Shortage => self.shortage,
        }
    }
}

impl Nation {
    /// Every trade of the open companies, the bank aside, in the order of their items,
    /// then the trades nobody practises (see trades.rs).
    pub fn trades(&self) -> Vec<Trade> {
        let mut items: Vec<u32> = self
            .companies
            .iter()
            .filter(|company| !company.closed && !company.is_bank())
            .map(|company| company.output())
            .collect();
        items.sort();
        items.dedup();

        let mut trades: Vec<Trade> = items
            .into_iter()
            .map(|item| {
                let companies = self.producers_of(item);
                let (mut gain, mut price, mut cost, mut shortage) = (0.0, 0.0, 0.0, 0.0);
                for &c in &companies {
                    let company = &self.companies[c];
                    gain += (company.price - company.unit_cost) * company.demand_ema;
                    price += company.price;
                    cost += company.unit_cost;
                    // The goods being made will serve some of the customers turned away
                    let served = company.last_sold.max(company.coming_per_day());
                    shortage += (company.last_demand - served).max(0.0) * company.price;
                }
                let margin = if cost > 0.0 { price / cost - 1.0 } else { 0.0 };
                Trade {
                    item,
                    gain,
                    margin,
                    shortage,
                    companies,
                    wanted: 0.0,
                }
            })
            .collect();

        // A trade nobody practises: what its customers wanted today, at the price a
        // newcomer would ask
        for factory in new_trades() {
            let item = factory.recipes[0].main_output();
            if !self.producers_of(item).is_empty() {
                continue;
            }
            let wanted = self.unserved.get(&item).copied().unwrap_or(0.0);
            trades.push(Trade {
                item,
                companies: Vec::new(),
                gain: 0.0,
                margin: 0.0,
                shortage: wanted * self.starting_price(&factory),
                wanted,
            });
        }
        trades
    }

    /// The recipe a newcomer in the trade would use: that of its companies, or the one
    /// the world knows for a trade nobody practises.
    fn recipe_of(&self, trade: &Trade) -> Recipe {
        match trade.companies.first() {
            Some(&c) => self.companies[c].recipe().clone(),
            None => {
                let factory = new_trade_making(trade.item).expect("a trade the world knows");
                factory.recipes[0].clone()
            }
        }
    }

    /// Where an input stands: for sale (someone has some, or sold some today), coming
    /// (only being made: the days until the first batch is ready), or missing.
    fn supply_of(&self, item: u32) -> Supply {
        let mut coming: Option<Day> = None;
        for c in self.sellers_of(item) {
            let company = &self.companies[c];
            let sold_today = if company.output() == item {
                company.last_sold
            } else {
                company.byproduct_market.sold_today
            };
            if company.for_sale_of(item) > 0.0 || sold_today > 0.0 {
                return Supply::ForSale;
            }
            if let Some(&ready) = company.batches_in_progress.iter().min() {
                let days = (ready - self.day).max(1);
                coming = Some(coming.map_or(days, |soonest| soonest.min(days)));
            }
        }
        match coming {
            Some(days) => Supply::Coming(days),
            None => Supply::Missing,
        }
    }

    /// The trade that makes this item, as what it makes or as its by-product: one
    /// practised, or else one nobody practises. A newcomer there counts on at least
    /// `wanted` a day. None if no trade makes it.
    fn trade_making(&self, item: u32, wanted: f64) -> Option<Trade> {
        let makes_it =
            |trade: &Trade| trade.item == item || self.recipe_of(trade).byproduct() == Some(item);
        let mut trade = self.trades().into_iter().find(makes_it)?;
        trade.wanted = trade.wanted.max(wanted);
        Some(trade)
    }

    /// What an entrepreneur does once they have looked at the inputs of the trade their
    /// signal points to, what the recipe makes again aside (the sourdough, the seed).
    /// An input that nobody has nor makes sends them to the trade that makes it instead,
    /// up the chain: a charcuterie without pork becomes a pig farm, which counts on the
    /// pork the charcuterie would need. An input that is only being made (pigs growing)
    /// makes them wait, unless they dare: with a chance equal to their Daring, they found
    /// anyway and borrow until it comes. Returns the trade and the days to wait for its
    /// inputs, or None if they wait.
    fn trade_to_found(
        &self,
        mut trade: Trade,
        daring: f64,
        rng: &mut StdRng,
    ) -> Option<(Trade, Day)> {
        let mut seen = vec![trade.item];
        loop {
            let recipe = self.recipe_of(&trade);
            let mut wait = 0;
            let mut missing = None;
            for &(input, qty) in &recipe.inputs {
                if recipe.outputs.iter().any(|&(output, _)| output == input) {
                    continue; // made again by the recipe: started at home
                }
                match self.supply_of(input) {
                    Supply::ForSale => {}
                    Supply::Coming(days) => wait = wait.max(days),
                    Supply::Missing => {
                        missing = Some((input, qty));
                        break;
                    }
                }
            }
            let Some((input, qty)) = missing else {
                if wait > 0 && !rng.random_bool(daring.clamp(0.0, 1.0)) {
                    return None;
                }
                return Some((trade, wait));
            };
            if seen.contains(&input) {
                return None; // the chain goes round: nothing to found
            }
            seen.push(input);
            let wanted = trade.wanted * qty / recipe.net_output();
            trade = self.trade_making(input, wanted)?;
        }
    }

    /// The price at which a newcomer starts a trade nobody practises: what a unit costs
    /// at today's prices and wage, and a fifth more, as a company's floor price.
    fn starting_price(&self, factory: &Factory) -> f64 {
        factory.recipes[0].unit_cost(&self.prices(), self.going_wage()) * MIN_MARGIN
    }

    /// The wage a founder pays in a trade nobody practises: the average wage of the day,
    /// and at least a bread.
    fn going_wage(&self) -> f64 {
        self.average_wage().max(self.bread_price())
    }

    /// The trade that a signal points to. No threshold: the founder counts on winning
    /// customers with a lower price, and fails if they do not come.
    pub fn spot(&self, signal: Signal) -> Option<Trade> {
        self.trades()
            .into_iter()
            .filter(|trade| trade.value(signal) > 0.0)
            .max_by(|a, b| a.value(signal).total_cmp(&b.value(signal)))
    }

    /// Each entrepreneur (Daring +0.4 or more) who owns no company looks for an
    /// opportunity about once a year, following a signal drawn from their Daring. They
    /// look at its inputs (see `trade_to_found`): they may go up the chain, or wait. In a
    /// trade where a company waits for a buyer, they take it over instead of founding one.
    /// Returns the number of companies taken over.
    pub fn found_companies(&mut self, rng: &mut StdRng) -> u32 {
        let today = self.day;
        let owners: HashSet<u32> = self
            .companies
            .iter()
            .filter(|company| !company.closed)
            .filter_map(|company| company.owner)
            .collect();
        let mut founders = Vec::new();
        for (index, citizen) in self.citizens.iter().enumerate() {
            let entrepreneur = citizen.is_adult(today)
                && citizen.genome.is_high(Trait::Daring)
                && !owners.contains(&citizen.id);
            if entrepreneur && rng.random_bool(LOOKS_PER_DAY) {
                founders.push(index);
            }
        }

        let mut taken_over = 0;
        for founder in founders {
            let daring = self.citizens[founder].genome.trait_value(Trait::Daring);
            let Some(spotted) = self.spot(Signal::choose(daring, rng)) else {
                continue;
            };
            let Some((trade, wait)) = self.trade_to_found(spotted, daring, rng) else {
                continue; // they wait for the inputs
            };
            match self.waiting_for_a_buyer(&trade) {
                Some(c) => {
                    // Only if the company would earn the interest of what they borrow
                    let price = self.companies[c].net_value().max(0.0);
                    let loan = price - self.spare_savings(founder).clamp(0.0, price);
                    if self.earns_its_interest(&self.companies[c], loan) {
                        self.take_over(founder, c);
                        taken_over += 1;
                    }
                }
                None => {
                    self.found_company(founder, &trade, wait);
                }
            }
        }
        taken_over
    }

    /// What a citizen has above their savings cushion, the most they put into a company.
    fn spare_savings(&self, citizen: usize) -> f64 {
        self.citizens[citizen].bank_account.balance - SAVINGS_CUSHION_BREADS * self.bread_price()
    }

    /// Would the company earn in a year at least the interest of `loan`, at today's rate
    /// for a founding loan? What it earns: (its price - what a unit costs at today's
    /// prices) × what it sells, or plans to sell, for a year. An entrepreneur borrows only
    /// then: a dear loan stops them instead of sinking them.
    fn earns_its_interest(&self, company: &Company, loan: f64) -> bool {
        if loan <= 0.0 {
            return true;
        }
        let unit_cost = company.recipe().unit_cost(&self.prices(), company.wage);
        let gain = (company.price - unit_cost) * company.demand_ema * DAYS_PER_YEAR as f64;
        loan * self.rates.founding <= gain
    }

    /// The company of this trade that has waited longest for a buyer, if any.
    fn waiting_for_a_buyer(&self, trade: &Trade) -> Option<usize> {
        trade
            .companies
            .iter()
            .filter_map(|&c| self.companies[c].ownerless_since.map(|since| (since, c)))
            .min()
            .map(|(_, c)| c)
    }

    /// An entrepreneur takes over a company that waits for a buyer. They pay what it is
    /// worth (see `net_value`; nothing if it owes more) to the State, which inherited
    /// it: their savings above their cushion first, and the bank lends the company the
    /// rest, as it does to found one. The company keeps its goods, its money, its debts
    /// and its workers. The buyer leaves their job to work there.
    pub fn take_over(&mut self, buyer: usize, c: usize) {
        let price = self.companies[c].net_value().max(0.0);
        let own = self.spare_savings(buyer).clamp(0.0, price);
        self.citizens[buyer].bank_account.balance -= own;
        self.treasury.balance += own;

        // The rest: lent to the company, which passes it on to the State
        let first_due = first_instalment_day(&self.companies[c], self.day, 0);
        let lent = self.lend_to_found(c, price - own, first_due);
        self.companies[c].bank_account.balance -= lent;
        self.treasury.balance += lent;

        let company = &mut self.companies[c];
        company.owner = Some(self.citizens[buyer].id);
        company.ownerless_since = None;
        let citizen = &mut self.citizens[buyer];
        citizen.employer = Some(c);
        citizen.hired_day = self.day;
    }

    /// An owner leaves their company to look for a job: it can no longer pay them, and
    /// they are in need. The company waits for a buyer.
    pub fn leave_company(&mut self, owner: usize, c: usize) {
        self.citizens[owner].employer = None;
        let company = &mut self.companies[c];
        company.owner = None;
        company.ownerless_since = Some(self.day);
    }

    /// A company that found no buyer within a month merges into the public company of
    /// its trade if a law says so (`merges_into`); otherwise it stays open, public, if a
    /// law says so (`becomes: public`); otherwise it closes for good. Returns the number
    /// of companies merged, and of those that became public.
    pub fn settle_ownerless_companies(&mut self, legislation: &Legislation) -> (u32, u32) {
        let (mut merged, mut nationalized) = (0, 0);
        for c in 0..self.companies.len() {
            let company = &self.companies[c];
            let Some(since) = company.ownerless_since else {
                continue;
            };
            if company.closed || self.day < since + TAKEOVER_DAYS {
                continue;
            }
            let me = EntityRef::Company(c);
            match legislation.merges(self, me) {
                Some(EntityRef::Company(public)) => {
                    self.merge(c, public);
                    merged += 1;
                }
                _ if legislation.nationalizes(self, me) => {
                    // The State, which inherited it, keeps it: it is public from now on
                    self.companies[c].ownerless_since = None;
                    nationalized += 1;
                }
                _ => self.close_company(c),
            }
        }
        (merged, nationalized)
    }

    /// The public company that would take this one in: the open public company that
    /// makes the same thing and sells the most, this one aside. None if there is none.
    pub fn public_company_of(&self, c: usize) -> Option<usize> {
        let demand = |c: usize| self.companies[c].demand_ema;
        self.producers_of(self.companies[c].output())
            .into_iter()
            .filter(|&other| other != c && !self.companies[other].is_private())
            .max_by(|&a, &b| demand(a).total_cmp(&demand(b)).then(b.cmp(&a)))
    }

    /// A company merges into another: its goods and what they cost, its work in
    /// progress, its land, its money, its loans and its workers pass to the other, which
    /// also gets its customers. It closes, empty. Its workers keep their seniority.
    fn merge(&mut self, c: usize, into: usize) {
        for citizen in &mut self.citizens {
            if citizen.employer == Some(c) {
                citizen.employer = Some(into);
            }
        }
        let gone = &mut self.companies[c];
        let stock = std::mem::take(&mut gone.inventory.stock);
        let batches = std::mem::take(&mut gone.batches_in_progress);
        let loans = std::mem::take(&mut gone.loans);
        let money = std::mem::take(&mut gone.bank_account.balance);
        let stock_cost = std::mem::take(&mut gone.stock_cost);
        let work_cost = std::mem::take(&mut gone.work_cost);
        let debt = std::mem::take(&mut gone.debt);
        let land = std::mem::take(&mut gone.land);
        let demand = gone.demand_ema;
        let revenue = gone.revenue_ema;
        gone.planned_output = 0.0;
        gone.closed = true;

        let public = &mut self.companies[into];
        for (item, quantity) in stock {
            public.inventory.add(item, quantity);
        }
        public.batches_in_progress.extend(batches);
        public.loans.extend(loans);
        public.bank_account.balance += money;
        public.stock_cost += stock_cost;
        public.work_cost += work_cost;
        public.debt += debt;
        public.land += land;
        public.demand_ema += demand;
        public.revenue_ema += revenue;
        let stock = public.inventory.get(public.output());
        if stock > 0.0 {
            public.cost_price = public.stock_cost / stock;
        }
    }

    /// The founder copies the recipe of the cheapest company of the trade and sells 5 %
    /// cheaper, or starts a trade nobody practises (see `new_trade`). They put in their
    /// savings above their cushion, up to the capital, and the bank lends the rest, if the
    /// company would earn its interest (see `earns_its_interest`): otherwise they found
    /// nothing (None). They leave their job to work there. `wait`: the days until its
    /// inputs come.
    pub fn found_company(&mut self, founder: usize, trade: &Trade, wait: Day) -> Option<usize> {
        let mut company = if trade.companies.is_empty() {
            self.new_trade(trade.item, trade.wanted)
        } else {
            self.copy_of_trade(trade)
        };
        company.owner = Some(self.citizens[founder].id);
        company.founded = self.day;
        company.revenue_ema = 0.0; // no sales yet: the bank lends on its founding loan only

        // An input that the recipe makes again and that nobody sells, like the baker's
        // sourdough, is started at home: enough for the first days of work
        let recipe = company.recipe().clone();
        let batches = (company.planned_output / recipe.net_output())
            .ceil()
            .max(1.0);
        for &(input, qty) in &recipe.inputs {
            let made_here = recipe.outputs.iter().any(|&(output, _)| output == input);
            if made_here && self.producers_of(input).is_empty() {
                company.inventory.add(input, qty * batches);
            }
        }

        let first_due = first_instalment_day(&company, self.day, wait); // its first goods

        // The capital: no money appears, it comes from the founder and from a loan
        let capital = self.founding_capital(&company, wait);
        let own = self.spare_savings(founder).clamp(0.0, capital);
        if !self.earns_its_interest(&company, capital - own) {
            return None;
        }
        self.citizens[founder].bank_account.balance -= own;
        company.bank_account.balance = own;
        self.companies.push(company);
        let index = self.companies.len() - 1;
        self.lend_to_found(index, capital - own, first_due);

        let citizen = &mut self.citizens[founder];
        citizen.employer = Some(index);
        citizen.hired_day = self.day;
        Some(index)
    }

    /// A copy of the cheapest company of the trade, 5 % cheaper, with the same wage. It
    /// counts on its share of the customers: the trade's demand split with one more
    /// company. A farm gets the land to feed them.
    fn copy_of_trade(&self, trade: &Trade) -> Company {
        let price = |c: &usize| self.companies[*c].price;
        let cheapest = *trade
            .companies
            .iter()
            .min_by(|a, b| price(a).total_cmp(&price(b)))
            .expect("a trade has companies");
        let template = &self.companies[cheapest];
        let factory = Factory {
            name: self.new_company_name(&template.factory.name),
            recipes: template.factory.recipes.clone(),
        };
        let demand: f64 = trade
            .companies
            .iter()
            .map(|&c| self.companies[c].demand_ema)
            .sum();
        let share_of_demand = demand / (trade.companies.len() + 1) as f64;
        let mut company = Company::new(factory, template.price * UNDERCUT, share_of_demand);
        if company.recipe().season.is_some() {
            company.land = company.recipe().land_for(share_of_demand);
        }
        company.wage = template.wage;
        company.byproduct_market.price = template.byproduct_market.price * UNDERCUT;
        company
    }

    /// A company of a trade nobody practises: the recipe the world knows (see trades.rs),
    /// the wage of the day, and the price that covers a unit's cost at today's prices
    /// with a fifth more. It counts on what its customers want each day (`wanted`).
    fn new_trade(&self, item: u32, wanted: f64) -> Company {
        let template = new_trade_making(item).expect("a trade nobody practises makes it");
        let price = self.starting_price(&template);
        let factory = Factory {
            name: self.new_company_name(&template.name),
            recipes: template.recipes,
        };
        let mut company = Company::new(factory, price, wanted);
        company.wage = self.going_wage();
        company
    }

    /// The capital of a new company: 100 breads, or what it costs until its first goods
    /// if more. A farm needs a year of its costs, seed included, until its first harvest;
    /// another company, the founder's wage and the inputs of what it plans to make until
    /// its first batch is ready: nearly a year for a pig farm, nothing more for a bakery.
    /// A founder who waits `wait` days for an input also pays their wage meanwhile.
    fn founding_capital(&self, company: &Company, wait: Day) -> f64 {
        let capital = CAPITAL_BREADS * self.bread_price();
        let recipe = company.recipe();
        let prices = self.prices();
        let inputs: f64 = recipe
            .inputs
            .iter()
            .map(|(item, qty)| qty * prices.get(item).copied().unwrap_or(0.0))
            .sum();
        if recipe.season.is_some() {
            let batch = recipe.labor * company.wage + inputs;
            return capital.max(company.land as f64 * batch);
        }
        let making = (recipe.days.max(1) - 1) as f64;
        let batches = company.planned_output / recipe.net_output() * making;
        capital.max((wait as f64 + making) * company.wage + batches * inputs)
    }

    /// A name for a new company of the same trade as `template`: "bakery 3" after
    /// "bakery A" and "bakery B", "salt works 2" after "salt works".
    fn new_company_name(&self, template: &str) -> String {
        let trade = trade_name(template);
        let count = self
            .companies
            .iter()
            .filter(|company| trade_name(&company.factory.name) == trade)
            .count();
        format!("{trade} {}", count + 1)
    }

    /// Every evening, each open private company gives its owner a tenth of its spare
    /// money left once all its debts are covered, those not due yet included: the loan
    /// that keeps a new farm or pig farm going until its first goods is not the owner's.
    /// It runs after the repayments: debts come first.
    pub fn pay_owners(&mut self) {
        let index_by_id = self.index_by_id();
        for company in &mut self.companies {
            let Some(owner) = company.owner else {
                continue;
            };
            let Some(&index) = index_by_id.get(&owner) else {
                continue;
            };
            if company.closed {
                continue;
            }
            let share = (company.spare_money() - company.debt).max(0.0) * OWNER_SHARE;
            company.bank_account.balance -= share;
            self.citizens[index].bank_account.balance += share;
            self.citizens[index].income += share;
            self.citizens[index].receive_other_income(share);
            self.accounts.owners_share += share;
        }
    }

    /// A private company closes for good. Its workers leave; its money pays back what it
    /// can of its debt, and the rest of the debt is wiped out, as in a bankruptcy. What is
    /// left goes to its owner, or to the State if it has none. Its stock is lost.
    pub fn close_company(&mut self, c: usize) {
        for citizen in &mut self.citizens {
            if citizen.employer == Some(c) {
                citizen.employer = None;
            }
        }
        // Its money pays back what it can, and the bank loses the rest (see finance.rs)
        let company = &self.companies[c];
        let repaid = company.debt.min(company.bank_account.balance);
        self.write_off(c, repaid);
        let company = &mut self.companies[c];
        let left = std::mem::take(&mut company.bank_account.balance);
        company.closed = true;
        company.planned_output = 0.0;
        company.batches_in_progress.clear();
        company.inventory.stock.clear();
        company.stock_cost = 0.0;
        company.work_cost = 0.0;
        let owner = company.owner;
        match owner.and_then(|id| self.citizens.iter_mut().find(|c| c.id == id)) {
            Some(citizen) => citizen.bank_account.balance += left,
            None => self.treasury.balance += left,
        }
    }

    /// When an owner dies, their companies pass to their partner, or else to their
    /// eldest child; the heir does not have to work there. Without heir, the State
    /// inherits them and they wait for a buyer. An heir may own several companies: one
    /// they founded, others they inherited.
    pub fn pass_on_companies(&mut self, dead: &Citizen) {
        let alive = |id: &u32| self.citizens.iter().any(|c| c.id == *id);
        let partner = dead.partner_id.filter(alive);
        let eldest_child = self
            .citizens
            .iter()
            .filter(|c| c.mother_id == Some(dead.id) || c.father_id == Some(dead.id))
            .min_by_key(|c| (c.birth_day, c.id))
            .map(|c| c.id);
        let heir = partner.or(eldest_child);

        for c in 0..self.companies.len() {
            if self.companies[c].closed || self.companies[c].owner != Some(dead.id) {
                continue;
            }
            let company = &mut self.companies[c];
            match heir {
                Some(heir) => company.owner = Some(heir),
                None => {
                    company.owner = None;
                    company.ownerless_since = Some(self.day);
                }
            }
        }
    }

    /// Companies that are still open, the bank included.
    pub fn open_companies(&self) -> usize {
        self.companies.iter().filter(|c| !c.closed).count()
    }
}

/// The first day a founding loan is paid back: once its first goods are made. That is
/// the next day for most trades, but for a farm its next harvest, for a pig farm 300
/// days later, and later still for a company that waits `wait` days for an input.
fn first_instalment_day(company: &Company, today: Day, wait: Day) -> Day {
    if company.recipe().season.is_some() {
        today + company.days_until_harvest(today)
    } else {
        today + wait + company.recipe().days.max(1)
    }
}

/// The name of a company without its letter or number: "bakery" for "bakery A" or
/// "bakery 3", "salt works" for "salt works".
fn trade_name(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((trade, mark)) if is_mark(mark) => trade,
        _ => name,
    }
}

/// A single capital letter, or a number.
fn is_mark(word: &str) -> bool {
    let letter = word.len() == 1 && word.chars().all(|c| c.is_ascii_uppercase());
    let number = !word.is_empty() && word.chars().all(|c| c.is_ascii_digit());
    letter || number
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;

    use super::*;
    use crate::law::Legislation;
    use crate::world::economy::{
        BRAN, BREAD, CHARCUTERIE, FLOUR, LOANS, PORK, Recipe, SALT, WATER, WHEAT, YEAST,
    };
    use crate::world::finance::{FOUNDING_LOAN_DAYS, MAX_LOAN_DAYS};
    use crate::world::genome::Genome;
    use crate::world::people::Gender;
    use crate::world::trades::{charcuterie, pig_farm};

    fn rng() -> StdRng {
        StdRng::seed_from_u64(1)
    }

    fn factory(name: &str, recipe: Recipe) -> Factory {
        Factory {
            name: name.to_string(),
            recipes: vec![recipe],
        }
    }

    /// A bakery that sells 300 breads a day at 1.0, for a cost of 0.3 each: a second
    /// bakery would sell 150, more than the 100 a baker makes in a day.
    fn bakery() -> Company {
        let recipe = Recipe {
            inputs: vec![(FLOUR, 1.0), (WATER, 0.65), (SALT, 0.02), (YEAST, 0.015)],
            outputs: vec![(BREAD, 3.0), (YEAST, 0.02)],
            labor: 0.03,
            days: 1,
            season: None,
        };
        let mut bakery = Company::new(factory("bakery A", recipe), 1.0, 300.0);
        bakery.unit_cost = 0.3;
        bakery
    }

    /// A farm that sells 100 kg of wheat a day at 0.5: a hectare takes 130 kg of seed and
    /// 80 days of work, is sown in October and gives 515 kg 280 days later.
    fn farm() -> Company {
        let recipe = Recipe {
            inputs: vec![(WHEAT, 130.0)],
            outputs: vec![(WHEAT, 515.0)],
            labor: 80.0,
            days: 280,
            season: Some((273, 303)),
        };
        let mut farm = Company::new(factory("farm", recipe), 0.5, 100.0);
        farm.unit_cost = 0.3;
        farm
    }

    fn bank() -> Company {
        let recipe = Recipe {
            outputs: vec![(LOANS, 1.0)],
            labor: 1.0,
            days: 1,
            ..Default::default()
        };
        Company::new(factory("bank", recipe), 0.0, 0.0)
    }

    /// A bakery (company 0), a bank (company 1), and an entrepreneur aged 30 (id 1) with
    /// these savings. Bread costs 1.0.
    fn nation_with_entrepreneur(savings: f64) -> Nation {
        let mut nation = Nation::new(1, "Test");
        nation.add_citizen(30, Gender::Female);
        nation.citizens[0].genome = Genome::default().with_trait(Trait::Daring, true);
        nation.citizens[0].bank_account.balance = savings;
        nation.companies.push(bakery());
        nation.companies.push(bank());
        nation
    }

    /// The entrepreneur of `nation_with_entrepreneur` founds a second bakery.
    fn found_a_bakery(nation: &mut Nation) -> usize {
        let trade = nation.spot(Signal::Gain).expect("room for a second bakery");
        nation.found_company(0, &trade, 0).unwrap()
    }

    fn draws(daring: f64, signal: Signal, rng: &mut StdRng) -> usize {
        (0..10_000)
            .filter(|_| Signal::choose(daring, rng) == signal)
            .count()
    }

    #[test]
    fn the_most_daring_aim_at_margins_and_the_least_daring_at_shortages() {
        let mut rng = rng();
        // Half the time the biggest gain, whatever the Daring
        assert!((4_800..5_200).contains(&draws(0.4, Signal::Gain, &mut rng)));
        // At +0.4: 20 % margins and 30 % shortages. At +1: no shortage at all
        assert!((1_800..2_200).contains(&draws(0.4, Signal::Margin, &mut rng)));
        assert!((2_800..3_200).contains(&draws(0.4, Signal::Shortage, &mut rng)));
        assert_eq!(draws(1.0, Signal::Shortage, &mut rng), 0);
    }

    #[test]
    fn a_founder_copies_a_trade_sells_cheaper_and_works_there() {
        let mut nation = nation_with_entrepreneur(200.0);
        let new = found_a_bakery(&mut nation);

        let company = &nation.companies[new];
        assert_eq!(company.factory.name, "bakery 2");
        assert_eq!(company.output(), BREAD);
        assert_eq!(company.owner, Some(1));
        assert!((company.price - 0.95).abs() < 1e-9);
        // 100 breads of capital, all from the savings above the cushion of 30 breads
        assert!((company.bank_account.balance - 100.0).abs() < 1e-9);
        assert_eq!(company.debt, 0.0);
        assert!((nation.citizens[0].bank_account.balance - 100.0).abs() < 1e-9);
        assert_eq!(nation.citizens[0].employer, Some(new));
        // Nobody sells sourdough: the founder starts their own
        assert!(company.inventory.get(YEAST) > 0.0);
    }

    #[test]
    fn the_bank_lends_what_the_founder_lacks() {
        let mut nation = nation_with_entrepreneur(80.0); // 50 breads above the cushion
        let new = found_a_bakery(&mut nation);

        let company = &nation.companies[new];
        assert!((company.bank_account.balance - 100.0).abs() < 1e-9);
        assert!((company.debt - 50.0).abs() < 1e-9);
        // Paid back over five years, from the next day
        assert_eq!(company.loans.len(), 1);
        assert_eq!(company.loans[0].end_day, FOUNDING_LOAN_DAYS as f64);
        assert!((nation.citizens[0].bank_account.balance - 30.0).abs() < 1e-9);
        assert!((nation.money_created - 50.0).abs() < 1e-9); // the central bank lent it
    }

    #[test]
    fn a_founder_without_savings_borrows_the_whole_capital_even_for_a_small_trade() {
        let mut nation = nation_with_entrepreneur(0.0);
        nation.companies[0].demand_ema = 2.0; // the bakery earns only 1.4 a day
        let new = found_a_bakery(&mut nation);

        let company = &nation.companies[new];
        assert!((company.bank_account.balance - 100.0).abs() < 1e-9);
        assert!((company.debt - 100.0).abs() < 1e-9);
        assert_eq!(nation.citizens[0].bank_account.balance, 0.0);
    }

    #[test]
    fn a_founder_does_not_borrow_when_the_company_would_not_earn_the_interest() {
        // A second bakery would sell 150 breads a day at 0.95, for a cost of 0.01 at
        // today's prices (nobody sells flour here): about 51 500 a year. It needs 100
        let mut nation = nation_with_entrepreneur(0.0);
        nation.rates.founding = 1_000.0; // 100 000 % a year: 100 000 of interest on 100
        let trade = nation.spot(Signal::Gain).unwrap();
        assert_eq!(nation.found_company(0, &trade, 0), None);
        assert_eq!(nation.companies.len(), 2); // nothing founded, nothing borrowed

        // With savings above the capital, they borrow nothing and found it
        nation.citizens[0].bank_account.balance = 200.0;
        assert!(nation.found_company(0, &trade, 0).is_some());
    }

    #[test]
    fn a_new_farm_borrows_a_year_of_costs_and_pays_back_after_its_first_harvest() {
        let mut nation = nation_with_entrepreneur(200.0);
        nation.companies.push(farm()); // company 2
        let trade = nation
            .trades()
            .into_iter()
            .find(|t| t.companies == [2])
            .unwrap();
        let new = nation.found_company(0, &trade, 0).unwrap();

        // Founded on day 0: sown in October (day 273), harvested 280 days later
        let company = &nation.companies[new];
        assert_eq!(company.loans[0].first_due, 273 + 280);
        // A year of costs: the hectares for its share of the sales, 50 kg a day, each with
        // 80 days of work and 130 kg of seed. The founder puts in 170, the bank the rest
        let year = company.land as f64 * (80.0 * company.wage + 130.0 * 0.5);
        assert!((company.bank_account.balance - year).abs() < 1e-6);
        assert!((company.debt - (year - 170.0)).abs() < 1e-6);

        nation.repay_debts();
        assert!((nation.companies[new].bank_account.balance - year).abs() < 1e-6);
        nation.day = 273 + 280; // the first harvest: it starts paying back
        nation.repay_debts();
        assert!(nation.companies[new].debt < year - 170.0);
    }

    #[test]
    fn an_entrepreneur_founds_a_trade_nobody_practises_when_its_customers_find_no_seller() {
        let mut nation = nation_with_entrepreneur(200.0); // bread at 1.0, nobody works
        assert!(nation.spot(Signal::Shortage).is_none());

        // Citizens wished for 4 kg of charcuterie this evening, and nobody sells any
        nation.unserved.insert(CHARCUTERIE, 4.0);
        let trade = nation.spot(Signal::Shortage).expect("a trade to found");
        assert_eq!(trade.item, CHARCUTERIE);
        assert!(trade.companies.is_empty());
        let new = nation.found_company(0, &trade, 0).unwrap();

        let company = &nation.companies[new];
        assert_eq!(company.factory.name, "charcuterie 1");
        assert_eq!(company.recipe().inputs, charcuterie().recipes[0].inputs);
        assert_eq!(company.owner, Some(1));
        assert_eq!(company.planned_output, 4.0);
        // Nobody works: the founder pays a bread a day. Nobody sells pork or salt yet: a
        // kilo costs a tenth of a day's work for 5.25 kg, and the price is a fifth more
        assert_eq!(company.wage, 1.0);
        assert!((company.price - 0.1 / 5.25 * 1.2).abs() < 1e-12);
        assert!((trade.shortage - 4.0 * company.price).abs() < 1e-12);
        assert_eq!(nation.citizens[0].employer, Some(new));
    }

    #[test]
    fn a_new_pig_farm_borrows_until_its_first_pigs_and_pays_back_after() {
        let mut nation = nation_with_entrepreneur(200.0); // 170 above the cushion
        let well = Recipe {
            outputs: vec![(WATER, 2000.0)],
            labor: 1.0,
            days: 1,
            ..Default::default()
        };
        nation
            .companies
            .push(Company::new(factory("well", well), 0.01, 100.0));
        nation.unserved.insert(PORK, 3.0); // a charcutier wants 3 kg of pork a day
        let trade = nation.spot(Signal::Shortage).unwrap();
        let new = nation.found_company(0, &trade, 0).unwrap();

        // Its first pigs come after 300 days: until then, the founder's wage, and the water
        // of a pig every 25 days (nobody sells bran here)
        let capital = 299.0 + 299.0 * 3.0 / 75.0 * 1500.0 * 0.01;
        let company = &nation.companies[new];
        assert_eq!(company.factory.name, "pig farm 1");
        assert!((company.bank_account.balance - capital).abs() < 1e-9);
        assert!((company.debt - (capital - 170.0)).abs() < 1e-9);
        assert_eq!(company.loans[0].first_due, 300);

        // The loan is not the owner's: they take no share of it, and nothing is paid back
        // before the pigs
        nation.repay_debts();
        nation.pay_owners();
        assert!((nation.citizens[0].bank_account.balance - 30.0).abs() < 1e-9);
        assert!((nation.companies[new].debt - (capital - 170.0)).abs() < 1e-9);
        nation.day = 300;
        nation.repay_debts();
        assert!(nation.companies[new].debt < capital - 170.0);
    }

    #[test]
    fn the_owner_takes_a_tenth_of_the_spare_money_every_evening() {
        let mut nation = nation_with_entrepreneur(200.0);
        let new = found_a_bakery(&mut nation);
        nation.companies[new].bank_account.balance = 1_000.0;
        let spare = nation.companies[new].spare_money();

        nation.pay_owners();

        let owner = nation.citizens[0].bank_account.balance;
        assert!((owner - (100.0 + spare * OWNER_SHARE)).abs() < 1e-9);
    }

    #[test]
    fn a_private_company_that_cannot_pay_back_in_ten_years_closes_for_good() {
        let mut nation = nation_with_entrepreneur(80.0); // its company borrows 50
        let new = found_a_bakery(&mut nation);
        nation.companies[new].bank_account.balance = 0.0;
        let loan = &mut nation.companies[new].loans[0];
        loan.end_day = (loan.start_day + MAX_LOAN_DAYS) as f64; // pushed back as far as it goes

        nation.day = 1;
        nation.repay_debts(); // one more instalment it cannot pay
        nation.check_bankruptcies();

        // Nothing to pay back: the bank loses the 50, and the owner keeps their 30
        let company = &nation.companies[new];
        assert!(company.closed);
        assert_eq!(company.debt, 0.0);
        assert!((nation.debts_written_off - 50.0).abs() < 1e-9);
        assert!((nation.citizens[0].bank_account.balance - 30.0).abs() < 1e-9);
        assert_eq!(nation.citizens[0].employer, None);
        assert!(!nation.producers_of(BREAD).contains(&new)); // it sells nothing any more
    }

    #[test]
    fn a_closed_company_pays_back_what_it_can_and_its_owner_gets_the_rest() {
        let mut nation = nation_with_entrepreneur(80.0); // its company borrows 50
        let new = found_a_bakery(&mut nation);
        nation.companies[new].bank_account.balance = 80.0;

        nation.close_company(new);

        // Its 80 pay back the loan of 50, and the 30 left go to the owner
        assert!((nation.money_destroyed - 50.0).abs() < 1e-9);
        assert!((nation.citizens[0].bank_account.balance - 60.0).abs() < 1e-9);
    }

    #[test]
    fn a_company_passes_to_the_partner_then_to_the_eldest_child() {
        let mut nation = nation_with_entrepreneur(200.0);
        nation.add_citizen(30, Gender::Male); // id 2
        nation.citizens[0].partner_id = Some(2);
        nation.citizens[1].partner_id = Some(1);
        nation.add_child(1, 2, Genome::default(), &mut rng()); // id 3
        let new = found_a_bakery(&mut nation);

        let founder = nation.citizens.remove(0);
        nation.pass_on_companies(&founder);
        assert_eq!(nation.companies[new].owner, Some(2));

        let partner = nation.citizens.remove(0);
        nation.pass_on_companies(&partner);
        assert_eq!(nation.companies[new].owner, Some(3));
        assert!(!nation.companies[new].closed);
    }

    /// The law that makes a company without buyer merge into the public company of its
    /// trade.
    fn merger_law() -> Legislation {
        Legislation::parse(
            "- law: fusion
  rules:
    - entity: Company
      merges_into: public",
        )
        .unwrap()
    }

    /// The bakery founded by the entrepreneur of `nation_with_entrepreneur`, whose
    /// founder dies without heir. It sells at 1.0, like the other: bread costs 1.0.
    fn bakery_without_owner(nation: &mut Nation) -> usize {
        let new = found_a_bakery(nation);
        nation.companies[new].price = 1.0;
        let founder = nation.citizens.remove(0);
        nation.pass_on_companies(&founder);
        new
    }

    #[test]
    fn without_heir_a_company_waits_a_month_for_a_buyer_then_closes() {
        let mut nation = nation_with_entrepreneur(200.0);
        let new = bakery_without_owner(&mut nation);
        assert!(!nation.companies[new].closed);
        assert_eq!(nation.companies[new].owner, None);
        assert_eq!(nation.companies[new].ownerless_since, Some(0));
        assert!(nation.companies[new].is_private()); // no dividend for all

        nation.day = TAKEOVER_DAYS - 1;
        nation.settle_ownerless_companies(&Legislation::none());
        assert!(!nation.companies[new].closed);

        // No buyer, no law: it closes, and the State inherits its money
        nation.day = TAKEOVER_DAYS;
        assert_eq!(
            nation.settle_ownerless_companies(&Legislation::none()),
            (0, 0)
        );
        assert!(nation.companies[new].closed);
        assert!((nation.treasury.balance - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_buyer_pays_what_the_company_is_worth_to_the_state_and_works_there() {
        let mut nation = nation_with_entrepreneur(200.0);
        let new = bakery_without_owner(&mut nation); // 100 in the bank, no debt
        nation.companies[new].stock_cost = 10.0;
        nation.add_citizen(40, Gender::Male); // id 2
        nation.citizens[0].bank_account.balance = 200.0; // 170 above the cushion

        nation.take_over(0, new);

        // Worth 110: its money and its goods at cost
        assert!((nation.treasury.balance - 110.0).abs() < 1e-9);
        assert!((nation.citizens[0].bank_account.balance - 90.0).abs() < 1e-9);
        let company = &nation.companies[new];
        assert_eq!(company.owner, Some(2));
        assert_eq!(company.ownerless_since, None);
        assert!((company.bank_account.balance - 100.0).abs() < 1e-9);
        assert_eq!(nation.citizens[0].employer, Some(new));
    }

    #[test]
    fn the_bank_lends_the_company_what_its_buyer_lacks() {
        let mut nation = nation_with_entrepreneur(200.0);
        let new = bakery_without_owner(&mut nation); // worth 100
        nation.add_citizen(40, Gender::Male); // id 2
        nation.citizens[0].bank_account.balance = 70.0; // 40 above the cushion

        nation.take_over(0, new);

        // The buyer puts in 40, the company borrows 60 over five years: the State gets 100
        assert!((nation.treasury.balance - 100.0).abs() < 1e-9);
        assert!((nation.citizens[0].bank_account.balance - 30.0).abs() < 1e-9);
        let company = &nation.companies[new];
        assert!((company.bank_account.balance - 100.0).abs() < 1e-9);
        assert!((company.debt - 60.0).abs() < 1e-9);
        assert_eq!(company.loans[0].end_day, FOUNDING_LOAN_DAYS as f64);
    }

    #[test]
    fn a_company_that_owes_more_than_it_is_worth_is_taken_over_for_nothing() {
        let mut nation = nation_with_entrepreneur(80.0); // 50 borrowed
        let new = bakery_without_owner(&mut nation);
        nation.companies[new].bank_account.balance = 20.0; // worth 20 - 50
        nation.add_citizen(40, Gender::Male); // id 2
        nation.citizens[0].bank_account.balance = 200.0;

        nation.take_over(0, new);

        assert_eq!(nation.treasury.balance, 0.0);
        assert!((nation.citizens[0].bank_account.balance - 200.0).abs() < 1e-9);
        assert!((nation.companies[new].debt - 50.0).abs() < 1e-9); // its debts go with it
    }

    #[test]
    fn a_law_makes_a_company_without_buyer_merge_into_the_public_company_of_its_trade() {
        let mut nation = nation_with_entrepreneur(80.0); // 100 in the bank, 50 borrowed
        let new = bakery_without_owner(&mut nation);
        nation.add_citizen(40, Gender::Male); // id 2, its baker since day 0
        nation.citizens[0].employer = Some(new);
        nation.companies[new].inventory.add(FLOUR, 10.0);
        nation.companies[new].work_cost = 5.0;
        let money = nation.companies[0].bank_account.balance;

        nation.day = TAKEOVER_DAYS;
        assert_eq!(nation.settle_ownerless_companies(&merger_law()), (1, 0));

        // Its money, its debts, its goods and their cost, and its baker pass to bakery A
        assert!(nation.companies[new].closed);
        let public = &nation.companies[0];
        assert!((public.bank_account.balance - (money + 100.0)).abs() < 1e-9);
        assert!((public.debt - 50.0).abs() < 1e-9);
        assert_eq!(public.loans.len(), 1);
        assert_eq!(public.inventory.get(FLOUR), 10.0);
        assert_eq!(public.work_cost, 5.0);
        assert_eq!(nation.citizens[0].employer, Some(0));
        assert_eq!(nation.citizens[0].hired_day, 0);
        assert_eq!(nation.companies[new].bank_account.balance, 0.0);
        assert_eq!(nation.companies[new].debt, 0.0);
    }

    #[test]
    fn a_law_keeps_public_a_company_without_buyer_that_is_the_only_one_of_its_trade() {
        let nationalization = Legislation::parse(
            "- law: nationalisation
  rules:
    - entity: Company
      becomes: public
      if: self.rivals == 0",
        )
        .unwrap();
        let mut nation = nation_with_entrepreneur(200.0);
        let new = bakery_without_owner(&mut nation);

        // Bakery A still makes bread: the new one is not the only one, and closes
        nation.day = TAKEOVER_DAYS;
        assert_eq!(nation.settle_ownerless_companies(&nationalization), (0, 0));
        assert!(nation.companies[new].closed);

        // Without bakery A, the next one without buyer is kept, public
        let mut nation = nation_with_entrepreneur(200.0);
        let new = bakery_without_owner(&mut nation);
        nation.companies[0].closed = true;
        nation.day = TAKEOVER_DAYS;
        assert_eq!(nation.settle_ownerless_companies(&nationalization), (0, 1));
        let company = &nation.companies[new];
        assert!(!company.closed);
        assert!(!company.is_private());
    }

    #[test]
    fn without_a_public_company_of_its_trade_a_company_without_buyer_closes() {
        let mut nation = nation_with_entrepreneur(200.0);
        let new = bakery_without_owner(&mut nation);
        nation.companies[0].owner = Some(99); // bakery A is private too

        nation.day = TAKEOVER_DAYS;
        assert_eq!(nation.settle_ownerless_companies(&merger_law()), (0, 0));

        assert!(nation.companies[new].closed);
        assert!((nation.treasury.balance - 100.0).abs() < 1e-9);
    }

    /// A company with 1 000 of `item` for sale, at 0.01.
    fn seller(name: &str, item: u32) -> Company {
        let recipe = Recipe {
            outputs: vec![(item, 100.0)],
            labor: 1.0,
            days: 1,
            ..Default::default()
        };
        let mut company = Company::new(factory(name, recipe), 0.01, 100.0);
        company.inventory.add(item, 1_000.0);
        company
    }

    /// A mill with 1 000 kg of bran to sell apart.
    fn mill_with_bran() -> Company {
        let recipe = Recipe {
            inputs: vec![(WHEAT, 500.0)],
            outputs: vec![(FLOUR, 390.0), (BRAN, 100.0)],
            labor: 1.0,
            days: 1,
            season: None,
        };
        let mut mill = Company::new(factory("mill", recipe), 1.0, 390.0);
        mill.inventory.add(BRAN, 1_000.0);
        mill
    }

    #[test]
    fn customers_turned_away_count_only_beyond_what_the_batches_in_progress_will_bring() {
        let mut nation = nation_with_entrepreneur(200.0);
        // A charcutier asked the pig farm for 3 kg of pork today, and it had none
        let mut farm = Company::new(pig_farm(), 1.0, 3.0);
        farm.last_demand = 3.0;
        nation.companies.push(farm);
        let shortage = |nation: &Nation| {
            let trades = nation.trades();
            trades
                .into_iter()
                .find(|t| t.item == PORK)
                .unwrap()
                .shortage
        };
        assert_eq!(shortage(&nation), 3.0);

        // Thirty pigs growing will bring 7.5 kg a day: no need for another pig farm
        nation.companies[2].batches_in_progress = vec![200; 30];
        assert_eq!(shortage(&nation), 0.0);
    }

    #[test]
    fn an_input_is_for_sale_coming_or_missing() {
        let mut nation = nation_with_entrepreneur(200.0);
        let mut well = seller("well", WATER);
        well.inventory.stock.clear(); // none left this evening
        well.last_sold = 50.0; // but it sold some today
        nation.companies.push(well);
        assert_eq!(nation.supply_of(WATER), Supply::ForSale);

        nation.companies[2].last_sold = 0.0;
        assert_eq!(nation.supply_of(WATER), Supply::Missing);

        nation.day = 10;
        nation.companies[2].batches_in_progress = vec![15, 12];
        assert_eq!(nation.supply_of(WATER), Supply::Coming(2));
    }

    #[test]
    fn an_entrepreneur_who_would_make_charcuterie_without_pork_founds_a_pig_farm_instead() {
        let mut nation = nation_with_entrepreneur(200.0);
        nation.companies.push(seller("well", WATER));
        nation.companies.push(seller("salt works", SALT));
        nation.companies.push(mill_with_bran());
        // Citizens wished for 4 kg of charcuterie, and nobody makes pork
        nation.unserved.insert(CHARCUTERIE, 4.0);
        let spotted = nation.spot(Signal::Shortage).unwrap();
        assert_eq!(spotted.item, CHARCUTERIE);

        let (trade, wait) = nation.trade_to_found(spotted, 0.4, &mut rng()).unwrap();
        assert_eq!((trade.item, wait), (PORK, 0));
        let new = nation.found_company(0, &trade, wait).unwrap();

        // It counts on the pork of 4 kg of charcuterie a day: 7.5 kg for 5.25
        let company = &nation.companies[new];
        assert_eq!(company.factory.name, "pig farm 1");
        assert!((company.planned_output - 4.0 * 7.5 / 5.25).abs() < 1e-9);
    }

    #[test]
    fn while_the_pigs_grow_a_prudent_founder_waits_and_a_daring_one_borrows_until_the_pork() {
        let mut nation = nation_with_entrepreneur(200.0); // bread and wage at 1.0
        nation.companies.push(seller("salt works", SALT));
        // A pig farm whose first pigs are ready in 100 days: no pork for sale yet
        let mut farm = Company::new(pig_farm(), 1.0, 3.0);
        farm.batches_in_progress = vec![110, 100];
        nation.companies.push(farm);
        nation.unserved.insert(CHARCUTERIE, 4.0);
        let spot = |nation: &Nation| nation.spot(Signal::Shortage).unwrap();

        // Without Daring, they always wait; with all of it, they always found
        let mut rng = rng();
        assert!(
            nation
                .trade_to_found(spot(&nation), 0.0, &mut rng)
                .is_none()
        );
        let (trade, wait) = nation.trade_to_found(spot(&nation), 1.0, &mut rng).unwrap();
        assert_eq!((trade.item, wait), (CHARCUTERIE, 100));

        // The founder borrows their wage until the pork comes and the first batch is
        // dried, with the pork and salt of the batches started meanwhile, and pays
        // nothing back before
        let new = nation.found_company(0, &trade, wait).unwrap();
        let company = &nation.companies[new];
        let inputs = 7.5 * 1.0 + 0.45 * 0.01;
        let capital = (100.0 + 89.0) * 1.0 + 4.0 / 5.25 * 89.0 * inputs;
        assert!((company.bank_account.balance - capital).abs() < 1e-9);
        assert_eq!(company.loans[0].first_due, 100 + 90);
    }
}
