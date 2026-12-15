//! The nation: its citizens, its companies, the State's treasury, and one day of life.

use std::collections::{BTreeMap, HashMap};

use rand::{Rng, rngs::StdRng, seq::IndexedRandom, seq::SliceRandom};

use super::economy::{
    BREAD, BankAccount, Company, FIREWOOD, INPUT_STOCK_DAYS, MIN_MARGIN, PRICE_DOWN_REFUSED,
    WAGE_DOWN, WAGE_UP, spoils_overnight,
};
use super::finance::Rates;
use super::people::{
    BREASTFEEDING_DAYS, COUPLE_CHANCE_PER_DAY, Citizen, FAMINE_BELOW, Gender, PREGNANCY_DAYS,
    Pregnancy, WOOD_PER_HOUSEHOLD, can_form_couple, daily_conception_chance,
};
use crate::calendar::{DAYS_PER_YEAR, Day, is_winter};
use crate::law::{Action, EntityRef, Legislation};

/// Customers do not notice a few percent: prices within 5 % of the cheapest count
/// as the same, and the customers share out between those sellers.
const SAME_PRICE: f64 = 1.05;

#[derive(Default)]
#[allow(dead_code)] // id and name are not printed yet
pub struct Nation {
    pub id: u32,
    pub name: String,
    pub citizens: Vec<Citizen>,
    pub companies: Vec<Company>,
    /// The State's money. Only the laws fill it and spend it.
    pub treasury: BankAccount,
    /// Current day of the simulation
    pub day: Day,
    /// Next free citizen id (ids are never reused)
    pub next_id: u32,
    /// Yearly interest rates of the central bank and of the bank (set in `main.rs`)
    pub rates: Rates,
    /// What the State owes the central bank (see `finance.rs`)
    pub state_debt: f64,
    /// Interest the State has run up this year, paid on the last day of the year
    pub state_interest_due: f64,
    /// Money created by the central bank's loans since day 0
    pub money_created: f64,
    /// Money paid back to the central bank since day 0: it no longer exists
    pub money_destroyed: f64,
    /// Companies gone bankrupt since day 0, and the debts this wiped out
    pub bankruptcies: u32,
    pub debts_written_off: f64,
}

/// What happened during a period: a day, a year, the time between two lines of a log.
#[derive(Default)]
pub struct Report {
    pub births: u32,
    pub deaths: u32,
    pub starved: u32,
    /// Deaths of citizens who were cold that day
    pub cold: u32,
    pub couples: u32,
    /// Money moved by each law, in the order of the law file
    pub law_payments: Vec<f64>,
}

impl Report {
    /// Adds what happened during another period (a day) to this one.
    pub fn add(&mut self, other: &Report) {
        self.births += other.births;
        self.deaths += other.deaths;
        self.starved += other.starved;
        self.cold += other.cold;
        self.couples += other.couples;
        self.add_law_payments(&other.law_payments);
    }

    fn add_law_payments(&mut self, moved: &[f64]) {
        if self.law_payments.len() < moved.len() {
            self.law_payments.resize(moved.len(), 0.0);
        }
        for (total, amount) in self.law_payments.iter_mut().zip(moved) {
            *total += amount;
        }
    }
}

impl Nation {
    pub fn new(id: u32, name: &str) -> Nation {
        Nation {
            id,
            name: name.to_string(),
            next_id: 1,
            ..Default::default()
        }
    }

    fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Adds a citizen of the given age (in years), with no known parents.
    pub fn add_citizen(&mut self, age: u32, gender: Gender, rng: &mut StdRng) {
        let id = self.new_id();
        let birth_day = self.day - age as Day * DAYS_PER_YEAR;
        self.citizens.push(Citizen::new(id, birth_day, gender, rng));
    }

    /// Adds a newborn. A baby has no money of its own.
    pub fn add_child(&mut self, mother_id: u32, father_id: u32, rng: &mut StdRng) {
        let id = self.new_id();
        let mut child = Citizen::new(id, self.day, Gender::random(rng), rng);
        child.bank_account.balance = 0.0;
        child.mother_id = Some(mother_id);
        child.father_id = Some(father_id);
        self.citizens.push(child);
    }

    /// Position of each citizen in the list, by id.
    pub fn index_by_id(&self) -> HashMap<u32, usize> {
        self.citizens
            .iter()
            .enumerate()
            .map(|(index, c)| (c.id, index))
            .collect()
    }

    /// The companies that make this item.
    pub fn producers_of(&self, item: u32) -> Vec<usize> {
        (0..self.companies.len())
            .filter(|&c| self.companies[c].output() == item)
            .collect()
    }

    /// The companies that make this item, cheapest first. Those that ask about the same
    /// price as the cheapest (see `SAME_PRICE`) come first, in random order.
    fn sellers_by_price(&self, item: u32, rng: &mut StdRng) -> Vec<usize> {
        let price = |seller: usize| self.companies[seller].price;
        let mut sellers = self.producers_of(item);
        sellers.sort_by(|&a, &b| price(a).total_cmp(&price(b)));
        if let Some(&cheapest) = sellers.first() {
            let same_price = sellers
                .iter()
                .take_while(|&&seller| price(seller) <= price(cheapest) * SAME_PRICE)
                .count();
            sellers[..same_price].shuffle(rng);
        }
        sellers
    }

    /// Where a customer goes: among the sellers that still have some for sale, one of
    /// the cheapest, at random (see `SAME_PRICE`). When all are sold out, the first
    /// seller notes the missed sale and will make more.
    /// Gives a position in `sellers`, which come from `sellers_by_price`.
    fn shop_for(&self, sellers: &[usize], rng: &mut StdRng) -> Option<usize> {
        let price = |position: usize| self.companies[sellers[position]].price;
        let open: Vec<usize> = (0..sellers.len())
            .filter(|&position| self.companies[sellers[position]].for_sale() > 0.0)
            .collect();
        let Some(cheapest) = open
            .iter()
            .map(|&position| price(position))
            .reduce(f64::min)
        else {
            return if sellers.is_empty() { None } else { Some(0) };
        };
        let same_price: Vec<usize> = open
            .into_iter()
            .filter(|&position| price(position) <= cheapest * SAME_PRICE)
            .collect();
        same_price.choose(rng).copied()
    }

    /// Current price of each item, by item id. With several makers, the average of
    /// their prices, weighted by what each plans to make (a maker that plans nothing
    /// does not count); if none plans anything, the lowest price.
    pub fn prices(&self) -> HashMap<u32, f64> {
        // For each item: the sum of price × plan, the sum of plans, the lowest price
        let mut sums: HashMap<u32, (f64, f64, f64)> = HashMap::new();
        for company in self.companies.iter().filter(|company| !company.is_bank()) {
            let sum = sums
                .entry(company.output())
                .or_insert((0.0, 0.0, f64::INFINITY));
            sum.0 += company.price * company.planned_output;
            sum.1 += company.planned_output;
            sum.2 = sum.2.min(company.price);
        }
        sums.into_iter()
            .map(|(item, (weighted, plans, lowest))| {
                let price = if plans > 0.0 {
                    weighted / plans
                } else {
                    lowest
                };
                (item, price)
            })
            .collect()
    }

    /// Citizens who have a job.
    pub fn workers(&self) -> usize {
        self.citizens
            .iter()
            .filter(|c| c.employer.is_some())
            .count()
    }

    /// Average wage paid today to those who have a job (0 if nobody works).
    pub fn average_wage(&self) -> f64 {
        let wages: f64 = self
            .citizens
            .iter()
            .filter(|c| c.employer.is_some())
            .map(|c| c.wage_today)
            .sum();
        wages / self.workers().max(1) as f64
    }

    pub fn workers_of(&self, company: usize) -> usize {
        self.citizens
            .iter()
            .filter(|c| c.employer == Some(company))
            .count()
    }

    /// All the money in the nation. Only the central bank creates money, when it lends,
    /// and destroys it, when it is paid back.
    pub fn total_money(&self) -> f64 {
        let citizens: f64 = self.citizens.iter().map(|c| c.bank_account.balance).sum();
        let companies: f64 = self.companies.iter().map(|c| c.bank_account.balance).sum();
        citizens + companies + self.treasury.balance
    }

    /// One day in the life of the nation.
    pub fn run_day(&mut self, legislation: &Legislation, rng: &mut StdRng, report: &mut Report) {
        // Work
        for company in &mut self.companies {
            company.start_day();
        }
        self.labor_market(legislation, rng);
        self.produce();
        self.buy_inputs(rng);
        let taxes = self.buy_bread(legislation, rng);
        report.add_law_payments(&taxes);
        let taxes = self.heat_homes(legislation, rng);
        report.add_law_payments(&taxes);

        // Evening: what the companies owe (wages, then interest), their prices and
        // plans for tomorrow, then what they pay back on their debts (see finance.rs)
        self.pay_wages(legislation);
        self.pay_interest();
        self.close_day();
        self.repay_debts();
        self.check_bankruptcies();

        // The laws: taxes, benefits, dividends... whatever the law file says
        let moved = legislation.apply_payments(self);
        report.add_law_payments(&moved);
        self.state_interest();

        // Life and death
        report.births += self.give_births(rng);
        self.conceive(rng);
        report.couples += self.form_couples(rng);
        let (deaths, starved, cold) = self.deaths(rng);
        report.deaths += deaths;
        report.starved += starved;
        report.cold += cold;
    }

    /// The labour market, every morning:
    /// 1. companies let go of the workers they no longer need, the most recent first,
    ///    when the law allows it;
    /// 2. unemployed adults, in random order, take the best paid open job;
    /// 3. wages move for tomorrow: up where jobs stayed open, down where people still
    ///    look for work.
    fn labor_market(&mut self, legislation: &Legislation, rng: &mut StdRng) {
        let today = self.day;
        let bread_price = self.prices()[&BREAD];

        // Nobody works for less than the price of a bread (a behaviour, not a law),
        // and a company offers at least the legal floor of all its workers
        for c in 0..self.companies.len() {
            let legal_minimum = self.legal_minimum_wage(legislation, c);
            let company = &mut self.companies[c];
            company.wage = company.wage.max(bread_price).max(legal_minimum);
        }

        // 1. Let go of extra workers, the most recent first, if the law allows it.
        //    A company may hire without money in hand: it pays in the evening, from its sales.
        let mut open_jobs = Vec::new();
        for c in 0..self.companies.len() {
            let needed = self.companies[c].workers_needed(today);
            let mut workers: Vec<usize> = (0..self.citizens.len())
                .filter(|&i| self.citizens[i].employer == Some(c))
                .collect();
            workers.sort_by_key(|&i| std::cmp::Reverse(self.citizens[i].hired_day));

            let mut extra = workers.len().saturating_sub(needed);
            for i in workers {
                if extra == 0 {
                    break;
                }
                let worker = EntityRef::Citizen(self.citizens[i].id);
                if legislation.allows(self, EntityRef::Company(c), Action::Fire, worker) {
                    self.citizens[i].employer = None;
                    extra -= 1;
                }
            }
            open_jobs.push(needed.saturating_sub(self.workers_of(c)));
        }

        // 2. Unemployed adults take the best paid open job
        let mut seekers: Vec<usize> = (0..self.citizens.len())
            .filter(|&i| self.citizens[i].is_adult(today) && self.citizens[i].employer.is_none())
            .collect();
        seekers.shuffle(rng);
        let mut still_seeking = 0;
        for i in seekers {
            let best_job = (0..self.companies.len())
                .filter(|&c| open_jobs[c] > 0)
                .max_by(|&a, &b| self.companies[a].wage.total_cmp(&self.companies[b].wage));
            match best_job {
                Some(c) => {
                    self.citizens[i].employer = Some(c);
                    self.citizens[i].hired_day = today;
                    open_jobs[c] -= 1;
                }
                None => still_seeking += 1,
            }
        }

        // 3. Wages move for tomorrow, but a company never pays more than what a worker
        //    brings in. The bank, which makes nothing, pays no more than the best wage
        //    of the others.
        let prices = self.prices();
        let best_wage = self
            .companies
            .iter()
            .filter(|company| !company.is_bank())
            .map(|company| company.wage)
            .fold(0.0, f64::max);
        for (c, company) in self.companies.iter_mut().enumerate() {
            if open_jobs[c] > 0 {
                company.wage *= WAGE_UP;
            } else if still_seeking > 0 {
                company.wage *= WAGE_DOWN;
            }
            let max_wage = if company.is_bank() {
                best_wage
            } else {
                company.max_wage(&prices)
            };
            if max_wage > 0.0 {
                company.wage = company.wage.min(max_wage);
            }
        }
    }

    /// The wage floor the law sets for every worker of this company: the lowest of their
    /// floors (0 without law). A company without workers looks at the floor of the adults
    /// it could hire, so that its costs and prices count the wage it will really pay.
    /// A worker with a higher floor, such as a senior one, gets it on payday.
    fn legal_minimum_wage(&self, legislation: &Legislation, company: usize) -> f64 {
        let payer = EntityRef::Company(company);
        let today = self.day;
        let has_workers = self.citizens.iter().any(|c| c.employer == Some(company));
        let floors = self.citizens.iter().filter_map(|citizen| {
            let person = EntityRef::Citizen(citizen.id);
            if has_workers && citizen.employer == Some(company) {
                Some(legislation.minimum_payment(self, payer, person))
            } else if !has_workers && citizen.is_adult(today) {
                Some(legislation.minimum_payment_if_hired(self, payer, person))
            } else {
                None
            }
        });
        floors.reduce(f64::min).unwrap_or(0.0)
    }

    /// Every company starts new batches with its workers and finishes the ready ones.
    fn produce(&mut self) {
        let today = self.day;
        for c in 0..self.companies.len() {
            let workers = self.workers_of(c);
            self.companies[c].start_batches(today, workers);
            self.companies[c].finish_batches(today);
        }
    }

    /// Each company buys the inputs it needs for the next few days of work, in whole
    /// batches: from the cheapest seller that has some, then from the next one. If all
    /// are sold out, the cheapest one notes the missed sale, so that it makes more.
    fn buy_inputs(&mut self, rng: &mut StdRng) {
        for buyer in 0..self.companies.len() {
            let recipe = self.companies[buyer].recipe().clone();
            let planned = self.companies[buyer].planned_output * INPUT_STOCK_DAYS;
            let batches = (planned / recipe.net_output()).ceil();

            for (item, qty) in &recipe.inputs {
                // Not from ourselves: our own seed or sourdough is not bought
                let sellers: Vec<usize> = self
                    .sellers_by_price(*item, rng)
                    .into_iter()
                    .filter(|&seller| seller != buyer)
                    .collect();
                let mut need = qty * batches - self.companies[buyer].inventory.get(*item);
                for &seller in &sellers {
                    if need > 0.0 && self.companies[seller].for_sale() > 0.0 {
                        need -= self.buy_from(buyer, seller, *item, need);
                    }
                }
                if need > 0.0 {
                    if let Some(&cheapest) = sellers.first() {
                        self.buy_from(buyer, cheapest, *item, need);
                    }
                }
            }
        }
    }

    /// One company buys up to `wanted` units from another, and borrows what it lacks
    /// to pay for what the seller has. Returns the quantity bought.
    fn buy_from(&mut self, buyer: usize, seller: usize, item: u32, wanted: f64) -> f64 {
        let price = self.companies[seller].price;
        let cost = wanted.min(self.companies[seller].for_sale()) * price;
        let lacking = cost - self.companies[buyer].bank_account.balance;
        if lacking > 0.0 {
            self.lend(buyer, lacking);
        }

        // Rust cannot lend two companies of the same list at once:
        // we take the buyer's money out for the sale, then put it back.
        let mut wallet = std::mem::take(&mut self.companies[buyer].bank_account);
        let affordable = (wallet.balance / price).floor();
        let bought =
            self.companies[seller].sell(wanted.min(affordable), &mut wallet, f64::INFINITY);
        self.companies[buyer].bank_account = wallet;
        self.companies[buyer].inventory.add(item, bought);
        bought
    }

    /// Who pays for this citizen's bread: the richest of the citizen and their close
    /// family (the partner for an adult, the parents for a child).
    fn payer_index(&self, index: usize, index_by_id: &HashMap<u32, usize>) -> usize {
        let citizen = &self.citizens[index];
        let family = if citizen.is_adult(self.day) {
            [citizen.partner_id, None]
        } else {
            [citizen.mother_id, citizen.father_id]
        };

        let mut payer = index;
        for id in family.into_iter().flatten() {
            if let Some(&relative) = index_by_id.get(&id) {
                if self.citizens[relative].bank_account.balance
                    > self.citizens[payer].bank_account.balance
                {
                    payer = relative;
                }
            }
        }
        payer
    }

    /// Every citizen tries to buy one bread, in random order (otherwise the same people
    /// would always find the shops empty), at the cheapest bakery that still has some.
    /// Returns the sales taxes collected, law by law.
    fn buy_bread(&mut self, legislation: &Legislation, rng: &mut StdRng) -> Vec<f64> {
        let bakeries = self.sellers_by_price(BREAD, rng);
        let index_by_id = self.index_by_id();

        // The tax the law adds to the price of a bread today (a VAT), law by law,
        // at each bakery
        let taxes: Vec<Vec<f64>> = bakeries
            .iter()
            .map(|&bakery| legislation.sales_taxes(self, EntityRef::Company(bakery)))
            .collect();
        let mut collected = vec![0.0; legislation.laws.len()];

        for index in random_order(self.citizens.len(), rng) {
            let eater = &self.citizens[index];
            // A hungry citizen pays any price they can afford
            let max_price = if eater.is_hungry() {
                f64::INFINITY
            } else {
                eater.max_bread_price
            };
            let payer = self.payer_index(index, &index_by_id);

            let mut sold = 0.0;
            if let Some(shop) = self.shop_for(&bakeries, rng) {
                let tax: f64 = taxes[shop].iter().sum();
                sold = self.companies[bakeries[shop]].sell_taxed(
                    1.0,
                    &mut self.citizens[payer].bank_account,
                    max_price,
                    tax,
                    &mut self.treasury,
                );
                for (total, tax) in collected.iter_mut().zip(&taxes[shop]) {
                    *total += tax * sold;
                }
            }
            self.citizens[index].live_one_day(sold >= 1.0);
        }
        collected
    }

    /// The id of the head of this citizen's household. A household is an adult, their
    /// partner, and their children who are not adults yet. In a couple, the head is the
    /// one with the smaller id. A child lives with their mother, or else their father;
    /// an orphan child lives alone.
    fn household_head(&self, index: usize, index_by_id: &HashMap<u32, usize>) -> u32 {
        let citizen = &self.citizens[index];
        if citizen.is_adult(self.day) {
            return match citizen.partner_id {
                Some(partner) if index_by_id.contains_key(&partner) => citizen.id.min(partner),
                _ => citizen.id,
            };
        }
        for parent in [citizen.mother_id, citizen.father_id].into_iter().flatten() {
            if let Some(&parent_index) = index_by_id.get(&parent) {
                return self.household_head(parent_index, index_by_id);
            }
        }
        citizen.id
    }

    /// In winter, every household tries to buy its day of firewood, in random order.
    /// The richest member pays. A household that cannot buy its whole day stays cold.
    /// Returns the sales taxes collected, law by law.
    fn heat_homes(&mut self, legislation: &Legislation, rng: &mut StdRng) -> Vec<f64> {
        for citizen in &mut self.citizens {
            citizen.cold = false;
        }
        if !is_winter(self.day) {
            return vec![];
        }
        let sawmills = self.sellers_by_price(FIREWOOD, rng);

        // Gather the households (in the order of their head's id, then shuffled)
        let index_by_id = self.index_by_id();
        let mut households: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for index in 0..self.citizens.len() {
            let head = self.household_head(index, &index_by_id);
            households.entry(head).or_default().push(index);
        }
        let mut households: Vec<Vec<usize>> = households.into_values().collect();
        households.shuffle(rng);

        // The tax the law adds to the price of firewood today, law by law, at each sawmill
        let taxes: Vec<Vec<f64>> = sawmills
            .iter()
            .map(|&sawmill| legislation.sales_taxes(self, EntityRef::Company(sawmill)))
            .collect();
        let mut collected = vec![0.0; legislation.laws.len()];

        for members in households {
            let balance = |index: &usize| self.citizens[*index].bank_account.balance;
            let payer = *members
                .iter()
                .max_by(|a, b| balance(a).total_cmp(&balance(b)))
                .unwrap();

            let mut sold = 0.0;
            if let Some(shop) = self.shop_for(&sawmills, rng) {
                let tax: f64 = taxes[shop].iter().sum();
                sold = self.companies[sawmills[shop]].sell_taxed(
                    WOOD_PER_HOUSEHOLD,
                    &mut self.citizens[payer].bank_account,
                    f64::INFINITY, // heating is vital in winter: any price they can afford
                    tax,
                    &mut self.treasury,
                );
                for (total, tax) in collected.iter_mut().zip(&taxes[shop]) {
                    *total += tax * sold;
                }
            }
            for member in members {
                self.citizens[member].cold = sold < WOOD_PER_HOUSEHOLD;
            }
        }
        collected
    }

    /// Evening: unsold bread is thrown away, then each company adjusts its price and plan.
    fn close_day(&mut self) {
        let today = self.day;
        let prices = self.prices();
        for company in &mut self.companies {
            if company.is_bank() {
                continue; // the bank sells no goods: no price, no plan
            }
            let left = company.for_sale();
            let output = company.output();
            if spoils_overnight(output) {
                company.inventory.stock.insert(output, 0.0);
            }
            let unit_cost = company.recipe().unit_cost(&prices, company.wage);
            company.adjust_market(today, left, unit_cost);
        }
        self.compete();
    }

    /// Competition: a company that saw no customer today while a rival making the
    /// same thing sold lowers its price, to win them back.
    fn compete(&mut self) {
        for c in 0..self.companies.len() {
            let company = &self.companies[c];
            let no_customer = company.last_demand == 0.0 && company.last_refused == 0;
            let rival_sold = self
                .producers_of(company.output())
                .iter()
                .any(|&rival| rival != c && self.companies[rival].last_sold > 0.0);
            if no_customer && rival_sold {
                let company = &mut self.companies[c];
                company.price =
                    (company.price * PRICE_DOWN_REFUSED).max(company.unit_cost * MIN_MARGIN);
            }
        }
    }

    /// Each worker gets their daily wage, and at least what the law requires.
    /// A company short of money borrows what it lacks, as far as it may. If it still
    /// cannot pay, the worker quits, and the company counts as one that could not pay.
    fn pay_wages(&mut self, legislation: &Legislation) {
        for citizen in &mut self.citizens {
            citizen.wage_today = 0.0;
        }

        for i in 0..self.citizens.len() {
            if let Some(c) = self.citizens[i].employer {
                let worker = EntityRef::Citizen(self.citizens[i].id);
                let legal_minimum =
                    legislation.minimum_payment(self, EntityRef::Company(c), worker);
                let wage = self.companies[c].wage.max(legal_minimum);

                let lacking = wage - self.companies[c].bank_account.balance;
                if lacking > 0.0 {
                    self.lend(c, lacking);
                }
                // A loan of exactly what was lacking may miss by a rounding error
                let balance = self.companies[c].bank_account.balance;
                if balance + 1e-9 >= wage {
                    let paid = wage.min(balance);
                    self.companies[c].bank_account.balance -= paid;
                    self.citizens[i].bank_account.balance += paid;
                    self.citizens[i].wage_today = paid;
                } else {
                    self.citizens[i].employer = None; // not paid: quits
                    self.companies[c].could_not_pay = true;
                }
            }
        }
    }

    /// Pregnancies that reach their term give a baby. Returns the number of births.
    fn give_births(&mut self, rng: &mut StdRng) -> u32 {
        let today = self.day;
        let mut parents = Vec::new();

        for woman in &mut self.citizens {
            if let Some(pregnancy) = woman.pregnancy {
                if pregnancy.due_day <= today {
                    parents.push((woman.id, pregnancy.father_id));
                    woman.pregnancy = None;
                    woman.fertile_from_day = today + BREASTFEEDING_DAYS;
                }
            }
        }

        for (mother_id, father_id) in &parents {
            self.add_child(*mother_id, *father_id, rng);
        }
        parents.len() as u32
    }

    /// Women in a couple may get pregnant. Returns the number of new pregnancies.
    fn conceive(&mut self, rng: &mut StdRng) -> u32 {
        let today = self.day;
        let mut count = 0;

        for woman in &mut self.citizens {
            let available = woman.gender == Gender::Female
                && woman.pregnancy.is_none()
                && today >= woman.fertile_from_day
                && woman.food_reserve >= FAMINE_BELOW;

            if let Some(father_id) = woman.partner_id {
                if available && rng.random_bool(daily_conception_chance(woman.age(today))) {
                    let due_day = today + PREGNANCY_DAYS;
                    woman.pregnancy = Some(Pregnancy { father_id, due_day });
                    count += 1;
                }
            }
        }
        count
    }

    /// Single adults meet at random and may form a couple. Returns the number of new couples.
    fn form_couples(&mut self, rng: &mut StdRng) -> u32 {
        let today = self.day;
        let bread_price = self.prices()[&BREAD];
        let mut women = Vec::new();
        let mut men = Vec::new();

        for (index, citizen) in self.citizens.iter().enumerate() {
            if citizen.is_adult(today) && citizen.partner_id.is_none() {
                match citizen.gender {
                    Gender::Female => women.push(index),
                    Gender::Male => men.push(index),
                }
            }
        }
        women.shuffle(rng);
        men.shuffle(rng);

        // Each single woman meets one random single man today
        let mut count = 0;
        for (&w, &m) in women.iter().zip(men.iter()) {
            let meets = rng.random_bool(COUPLE_CHANCE_PER_DAY);
            if meets && can_form_couple(&self.citizens[w], &self.citizens[m], today, bread_price) {
                let woman_id = self.citizens[w].id;
                let man_id = self.citizens[m].id;
                self.citizens[w].partner_id = Some(man_id);
                self.citizens[m].partner_id = Some(woman_id);
                count += 1;
            }
        }
        count
    }

    /// Deaths from age, illness, hunger and cold.
    /// Returns (all deaths, deaths from hunger, deaths of citizens who were cold).
    fn deaths(&mut self, rng: &mut StdRng) -> (u32, u32, u32) {
        let today = self.day;
        let mut dead_ids = Vec::new();
        let mut starved = 0;
        let mut cold = 0;

        for citizen in &self.citizens {
            if citizen.food_reserve <= 0.0 {
                dead_ids.push(citizen.id);
                starved += 1;
            } else if rng.random_bool(citizen.death_chance_today(today)) {
                dead_ids.push(citizen.id);
                if citizen.cold {
                    cold += 1;
                }
            }
        }

        for id in &dead_ids {
            self.bury(*id);
        }
        (dead_ids.len() as u32, starved, cold)
    }

    /// Removes a dead citizen. The partner inherits, otherwise the children share.
    /// With no heir, the money goes to the State, so that none is lost.
    fn bury(&mut self, id: u32) {
        let index = self.citizens.iter().position(|c| c.id == id).unwrap();
        let dead = self.citizens.remove(index);
        let money = dead.bank_account.balance;

        if let Some(partner_id) = dead.partner_id {
            if let Some(partner) = self.citizens.iter_mut().find(|c| c.id == partner_id) {
                partner.partner_id = None; // widowed
                partner.bank_account.balance += money;
                return;
            }
        }

        let heirs: Vec<&mut Citizen> = self
            .citizens
            .iter_mut()
            .filter(|c| c.mother_id == Some(id) || c.father_id == Some(id))
            .collect();
        if heirs.is_empty() {
            self.treasury.balance += money;
            return;
        }
        let share = money / heirs.len() as f64;
        for heir in heirs {
            heir.bank_account.balance += share;
        }
    }
}

/// Customers or job seekers come in a random order.
fn random_order(n: usize, rng: &mut StdRng) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    order.shuffle(rng);
    order
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;

    use super::*;
    use crate::world::economy::{
        COMPANY_START_MONEY, FLOUR, Factory, LOGS, Recipe, START_WAGE, WATER,
    };
    use crate::world::finance::Rates;
    use crate::world::start::create_nation;

    fn rng() -> StdRng {
        StdRng::seed_from_u64(1)
    }

    /// Reads laws written as an indented block inside a test.
    fn laws(text: &str) -> Legislation {
        let margin = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start().len())
            .min()
            .unwrap_or(0);
        let lines: Vec<&str> = text
            .lines()
            .map(|line| line.get(margin..).unwrap_or(""))
            .collect();
        Legislation::parse(&lines.join("\n")).unwrap()
    }

    /// Test company making bread from water and flour:
    /// price 1.0, wage 1.0, 5 breads a day planned, 1 worker-day per batch of 1 bread.
    fn bread_company() -> Company {
        let recipe = Recipe {
            inputs: vec![(WATER, 1.0), (FLOUR, 1.0)],
            outputs: vec![(BREAD, 1.0)],
            labor: 1.0,
            days: 1,
            season: None,
        };
        Company::new(
            Factory {
                name: "bakery".to_string(),
                recipes: vec![recipe],
            },
            1.0,
            5.0,
        )
    }

    /// Test well: 10 L a day planned, 10 L per worker-day, sold 1.0 per L.
    fn water_company() -> Company {
        let recipe = Recipe {
            outputs: vec![(WATER, 10.0)],
            labor: 1.0,
            days: 1,
            ..Default::default()
        };
        Company::new(
            Factory {
                name: "well".to_string(),
                recipes: vec![recipe],
            },
            1.0,
            10.0,
        )
    }

    /// Test sawmill: logs → firewood, at 0.02 per kg, with 100 kg in stock.
    fn sawmill_company() -> Company {
        let recipe = Recipe {
            inputs: vec![(LOGS, 1000.0)],
            outputs: vec![(FIREWOOD, 950.0)],
            labor: 1.0,
            days: 1,
            season: None,
        };
        let mut sawmill = Company::new(
            Factory {
                name: "sawmill".to_string(),
                recipes: vec![recipe],
            },
            0.02,
            0.0,
        );
        sawmill.inventory.add(FIREWOOD, 100.0);
        sawmill
    }

    /// Gives the test bakery water and flour for 100 breads.
    fn stock_the_bakery(nation: &mut Nation) {
        nation.companies[0].inventory.add(WATER, 100.0);
        nation.companies[0].inventory.add(FLOUR, 100.0);
    }

    /// Nation on day 0 with one couple aged 25, ids 1 (woman) and 2 (man), and a bakery.
    fn nation_with_couple() -> Nation {
        let mut rng = rng();
        let mut nation = Nation::new(1, "Test");
        nation.add_citizen(25, Gender::Female, &mut rng);
        nation.add_citizen(25, Gender::Male, &mut rng);
        nation.citizens[0].partner_id = Some(2);
        nation.citizens[1].partner_id = Some(1);
        nation.companies.push(bread_company());
        nation
    }

    // ---------- Work ----------

    #[test]
    fn job_seekers_take_the_best_paid_job() {
        let mut nation = nation_with_couple(); // the bakery wants 5 workers, pays 1.0
        stock_the_bakery(&mut nation);
        let mut well = water_company(); // wants 1 worker
        well.wage = 3.0; // and pays better
        nation.companies.push(well);

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.workers_of(1), 1); // the better job is taken first
        assert_eq!(nation.workers_of(0), 1);
        assert_eq!(nation.citizens[0].hired_day, 0);
    }

    #[test]
    fn open_jobs_raise_the_wage() {
        let mut nation = nation_with_couple();
        nation.citizens.clear(); // nobody to hire
        nation.companies.push(water_company());

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.companies[1].wage, START_WAGE * WAGE_UP);
    }

    #[test]
    fn a_job_lasts_until_the_company_lets_the_worker_go() {
        let mut nation = nation_with_couple();
        stock_the_bakery(&mut nation);
        nation.citizens[0].employer = Some(0);
        nation.citizens[1].employer = Some(0);
        nation.citizens[1].hired_day = -5; // hired before the woman

        nation.companies[0].planned_output = 5.0; // needs both
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.workers_of(0), 2);

        nation.companies[0].planned_output = 1.0; // needs only one: the most recent leaves
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.citizens[0].employer, None);
        assert_eq!(nation.citizens[1].employer, Some(0));
    }

    #[test]
    fn a_contract_law_protects_recent_workers() {
        let contract = laws(
            "
            - law: contrat
              rules:
                - entity: Company
                  cannot: fire
                  who: employees
                  if: target.days_employed < 30
            ",
        );
        let mut nation = nation_with_couple();
        nation.day = 100;
        nation.citizens[0].employer = Some(0);
        nation.citizens[0].hired_day = 90; // 10 days ago: protected
        nation.citizens[1].employer = Some(0);
        nation.citizens[1].hired_day = 20; // 80 days ago: can be let go
        nation.companies[0].planned_output = 1.0; // needs only one

        nation.labor_market(&contract, &mut rng());

        assert_eq!(nation.citizens[0].employer, Some(0));
        assert_eq!(nation.citizens[1].employer, None);
    }

    #[test]
    fn a_minimum_wage_law_raises_the_wage_paid() {
        let minimum_wage = laws(
            "
            - law: salaire minimum
              rules:
                - entity: Company
                  pays_at_least: price.bread * 4
                  to: employees
            ",
        );
        let mut nation = nation_with_couple(); // bread costs 1.0, the bakery offers 1.0
        nation.citizens[0].employer = Some(0);

        nation.pay_wages(&minimum_wage);

        assert_eq!(nation.citizens[0].wage_today, 4.0);
        assert_eq!(nation.citizens[0].bank_account.balance, 104.0);
        assert_eq!(
            nation.companies[0].bank_account.balance,
            COMPANY_START_MONEY - 4.0
        );
    }

    #[test]
    fn a_company_without_workers_counts_the_wage_it_would_pay() {
        let minimum_wage = laws(
            "
            - law: salaire minimum
              rules:
                - entity: Company
                  pays_at_least: 5
                  to: employees
            ",
        );
        let nation = nation_with_couple(); // nobody works at the bakery yet
        assert_eq!(nation.legal_minimum_wage(&minimum_wage, 0), 5.0);
    }

    #[test]
    fn a_floor_for_senior_workers_only_raises_their_wage() {
        let seniority = laws(
            "
            - law: ancienneté
              rules:
                - entity: Company
                  pays_at_least: price.bread * 3
                  to: employees
                  if: target.days_employed >= 365
            ",
        );
        let mut nation = nation_with_couple(); // the bakery offers 1.0
        nation.day = 400;
        nation.citizens[0].employer = Some(0);
        nation.citizens[0].hired_day = 390; // 10 days
        nation.citizens[1].employer = Some(0);
        nation.citizens[1].hired_day = 0; // 400 days

        assert_eq!(nation.legal_minimum_wage(&seniority, 0), 0.0); // not a floor for all
        nation.pay_wages(&seniority);

        assert_eq!(nation.citizens[0].wage_today, 1.0);
        assert_eq!(nation.citizens[1].wage_today, 3.0);
    }

    #[test]
    fn a_vat_is_paid_by_the_buyer_and_goes_to_the_state() {
        let vat = laws(
            "
            - law: TVA
              rules:
                - entity: Company
                  adds_to_price: self.price * 0.2
                  to: State
            ",
        );
        let mut nation = nation_with_couple(); // bread costs 1.0
        nation.companies[0].inventory.add(BREAD, 2.0);
        for citizen in &mut nation.citizens {
            citizen.max_bread_price = 3.0; // both accept 1.2
        }

        let taxes = nation.buy_bread(&vat, &mut rng());

        assert_eq!(taxes.len(), 1);
        assert!((taxes[0] - 0.4).abs() < 1e-9); // 2 breads × 0.2
        assert!((nation.treasury.balance - 0.4).abs() < 1e-9);
        assert_eq!(
            nation.companies[0].bank_account.balance,
            COMPANY_START_MONEY + 2.0
        );
        let spent: f64 = nation
            .citizens
            .iter()
            .map(|c| 100.0 - c.bank_account.balance)
            .sum();
        assert!((spent - 2.4).abs() < 1e-9);
    }

    #[test]
    fn unpaid_worker_quits_and_the_company_is_in_trouble() {
        let mut nation = nation_with_couple(); // no bank: no loan
        nation.citizens[0].employer = Some(0);
        nation.citizens[1].employer = Some(0);
        nation.companies[0].bank_account.balance = 0.5; // less than a wage

        nation.pay_wages(&Legislation::none());

        assert_eq!(nation.citizens[0].employer, None);
        assert_eq!(nation.citizens[0].wage_today, 0.0);
        assert_eq!(nation.citizens[0].bank_account.balance, 100.0);
        assert!(nation.companies[0].in_trouble());
    }

    #[test]
    fn a_law_can_be_about_one_trade_only() {
        let contract = laws(
            "
            - law: contrat des scieurs
              rules:
                - entity: Company
                  makes: firewood
                  cannot: fire
                  who: employees
            ",
        );
        let mut nation = nation_with_couple(); // the bakery: it makes bread
        nation.citizens[0].employer = Some(0);
        nation.citizens[1].employer = Some(0);
        nation.citizens[1].hired_day = -5; // hired before the woman
        nation.companies[0].planned_output = 0.0; // needs only the one who runs it

        nation.labor_market(&contract, &mut rng());

        assert_eq!(nation.citizens[0].employer, None); // the law does not protect bakers
        assert_eq!(nation.citizens[1].employer, Some(0));
    }

    #[test]
    fn every_company_keeps_one_worker() {
        let mut nation = nation_with_couple(); // the bakery has nothing to bake with

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.workers_of(0), 1); // the one who runs it
    }

    // ---------- Competition ----------

    /// A nation of 40 citizens who accept any price up to 3.0, and two bakeries
    /// with 100 breads each, at these prices.
    fn two_bakeries(prices: [f64; 2]) -> Nation {
        let mut rng = rng();
        let mut nation = Nation::new(1, "Test");
        for _ in 0..40 {
            nation.add_citizen(30, Gender::Female, &mut rng);
        }
        for citizen in &mut nation.citizens {
            citizen.max_bread_price = 3.0;
        }
        for price in prices {
            let mut bakery = bread_company();
            bakery.price = price;
            bakery.inventory.add(BREAD, 100.0);
            nation.companies.push(bakery);
        }
        nation
    }

    #[test]
    fn customers_go_to_the_cheapest_bakery() {
        let mut nation = two_bakeries([1.0, 0.5]);

        nation.buy_bread(&Legislation::none(), &mut rng());

        assert_eq!(nation.companies[0].last_sold, 0.0);
        assert_eq!(nation.companies[1].last_sold, 40.0);
    }

    #[test]
    fn customers_share_out_between_bakeries_at_about_the_same_price() {
        let mut nation = two_bakeries([1.0, 1.04]); // less than 5 % apart

        nation.buy_bread(&Legislation::none(), &mut rng());

        assert!(nation.companies[0].last_sold >= 10.0);
        assert!(nation.companies[1].last_sold >= 10.0);
    }

    #[test]
    fn a_seller_without_customers_lowers_its_price_when_a_rival_sells() {
        let mut nation = two_bakeries([1.0, 1.0]);
        nation.companies[1].last_sold = 3.0; // the rival sold, bakery 0 saw nobody

        nation.compete();

        assert_eq!(nation.companies[0].price, PRICE_DOWN_REFUSED);
        assert_eq!(nation.companies[1].price, 1.0);
    }

    #[test]
    fn companies_buy_their_inputs_from_each_other() {
        let mut nation = nation_with_couple();
        let mut well = water_company();
        well.price = 0.5;
        well.inventory.add(WATER, 100.0);
        nation.companies.push(well);

        nation.buy_inputs(&mut rng());

        // The bakery plans 5 breads a day and keeps 3 days of water: 15 L at 0.5
        assert_eq!(nation.companies[0].inventory.get(WATER), 15.0);
        assert_eq!(nation.companies[1].inventory.get(WATER), 85.0);
        assert_eq!(
            nation.companies[0].bank_account.balance,
            COMPANY_START_MONEY - 7.5
        );
    }

    // ---------- Heating ----------

    #[test]
    fn households_are_couples_with_their_children() {
        let mut rng = rng();
        let mut nation = nation_with_couple(); // ids 1 and 2
        nation.add_child(1, 2, &mut rng); // id 3
        nation.add_citizen(30, Gender::Male, &mut rng); // id 4, single
        let index_by_id = nation.index_by_id();

        let heads: Vec<u32> = (0..4)
            .map(|index| nation.household_head(index, &index_by_id))
            .collect();

        assert_eq!(heads, vec![1, 1, 1, 4]);
    }

    #[test]
    fn a_household_buys_one_day_of_wood_for_all_its_members() {
        let mut nation = nation_with_couple(); // day 0: the 1st of January
        nation.add_child(1, 2, &mut rng());
        nation.companies.push(sawmill_company());

        nation.heat_homes(&Legislation::none(), &mut rng());

        let left = nation.companies[1].inventory.get(FIREWOOD);
        assert_eq!(left, 100.0 - WOOD_PER_HOUSEHOLD); // one fire for the three of them
        assert!(nation.citizens.iter().all(|citizen| !citizen.cold));
    }

    #[test]
    fn a_household_that_cannot_pay_stays_cold() {
        let mut nation = nation_with_couple();
        nation.companies.push(sawmill_company());
        nation.companies[1].price = 10.0; // a day of wood costs 150, more than they have

        nation.heat_homes(&Legislation::none(), &mut rng());

        assert!(nation.citizens.iter().all(|citizen| citizen.cold));
    }

    #[test]
    fn nobody_burns_wood_outside_winter() {
        let mut nation = nation_with_couple();
        nation.day = 200; // in July
        nation.companies.push(sawmill_company());

        nation.heat_homes(&Legislation::none(), &mut rng());

        assert_eq!(nation.companies[1].inventory.get(FIREWOOD), 100.0);
        assert!(nation.citizens.iter().all(|citizen| !citizen.cold));
    }

    // ---------- Births ----------

    #[test]
    fn newborn_has_parents_age_zero_and_no_money() {
        let mut nation = nation_with_couple();
        nation.add_child(1, 2, &mut rng());
        let child = &nation.citizens[2];

        assert_eq!(child.id, 3);
        assert_eq!((child.mother_id, child.father_id), (Some(1), Some(2)));
        assert_eq!(child.age(nation.day), 0);
        assert_eq!(child.bank_account.balance, 0.0);
    }

    #[test]
    fn pregnancy_at_term_gives_a_baby_then_breastfeeding() {
        let mut nation = nation_with_couple();
        nation.citizens[0].pregnancy = Some(Pregnancy {
            father_id: 2,
            due_day: 10,
        });
        nation.day = 10;

        let births = nation.give_births(&mut rng());

        assert_eq!(births, 1);
        assert_eq!(nation.citizens.len(), 3);
        assert!(nation.citizens[0].pregnancy.is_none());
        assert_eq!(nation.citizens[0].fertile_from_day, 10 + BREASTFEEDING_DAYS);
    }

    #[test]
    fn pregnancy_before_term_gives_nothing() {
        let mut nation = nation_with_couple();
        nation.citizens[0].pregnancy = Some(Pregnancy {
            father_id: 2,
            due_day: 10,
        });
        nation.day = 9;

        assert_eq!(nation.give_births(&mut rng()), 0);
        assert_eq!(nation.citizens.len(), 2);
    }

    #[test]
    fn single_or_starving_women_do_not_conceive() {
        let mut rng = rng();
        let mut nation = nation_with_couple();
        nation.citizens[0].food_reserve = FAMINE_BELOW - 1.0;
        nation.add_citizen(25, Gender::Female, &mut rng); // single

        for day in 0..2000 {
            nation.day = day;
            assert_eq!(nation.conceive(&mut rng), 0);
        }
    }

    #[test]
    fn woman_in_a_couple_ends_up_pregnant() {
        let mut rng = rng();
        let mut nation = nation_with_couple();

        for day in 0..2000 {
            nation.day = day;
            nation.conceive(&mut rng);
        }

        let pregnancy = nation.citizens[0].pregnancy.expect("should be pregnant");
        assert_eq!(pregnancy.father_id, 2);
    }

    // ---------- Food and deaths ----------

    #[test]
    fn richest_of_the_family_pays_for_bread() {
        let mut nation = nation_with_couple();
        nation.add_child(1, 2, &mut rng());
        nation.citizens[1].bank_account.balance = 300.0; // the father is richer
        let index_by_id = nation.index_by_id();

        assert_eq!(nation.payer_index(2, &index_by_id), 1); // child -> father
        assert_eq!(nation.payer_index(0, &index_by_id), 1); // wife -> husband
        assert_eq!(nation.payer_index(1, &index_by_id), 1); // pays for himself
    }

    #[test]
    fn starving_citizen_dies() {
        let mut nation = nation_with_couple();
        nation.citizens[1].food_reserve = 0.0;

        let (deaths, starved, _) = nation.deaths(&mut rng());

        assert!(deaths >= 1);
        assert_eq!(starved, 1);
        assert!(nation.citizens.iter().all(|c| c.id != 2));
    }

    #[test]
    fn partner_inherits_and_becomes_single() {
        let mut nation = nation_with_couple();

        nation.bury(2);

        assert_eq!(nation.citizens.len(), 1);
        assert_eq!(nation.citizens[0].partner_id, None);
        assert_eq!(nation.citizens[0].bank_account.balance, 200.0);
    }

    #[test]
    fn children_share_when_there_is_no_partner() {
        let mut rng = rng();
        let mut nation = nation_with_couple();
        nation.add_child(1, 2, &mut rng);
        nation.add_child(1, 2, &mut rng);

        nation.bury(2); // the father dies: the mother inherits 100
        nation.bury(1); // then the mother: her 200 go to the two children

        assert_eq!(nation.citizens.len(), 2);
        assert!(
            nation
                .citizens
                .iter()
                .all(|c| c.bank_account.balance == 100.0)
        );
    }

    #[test]
    fn without_heir_the_state_inherits() {
        let mut rng = rng();
        let mut nation = nation_with_couple();
        nation.add_citizen(30, Gender::Male, &mut rng); // single, no children

        nation.bury(3);

        assert_eq!(nation.treasury.balance, 100.0);
    }

    // ---------- The whole nation ----------

    /// Runs the default nation for some years and checks that money only appears when
    /// the central bank lends, and only disappears when it is paid back.
    fn check_money_only_moves_through_the_central_bank(legislation: &Legislation, years: Day) {
        let mut rng = rng();
        let mut nation = create_nation(60, &mut rng);
        nation.rates = Rates {
            central_bank: 0.02,
            bank: 0.05,
        };
        let money_at_start = nation.total_money();
        let mut report = Report::default();

        for day in 0..years * DAYS_PER_YEAR {
            nation.day = day;
            nation.run_day(legislation, &mut rng, &mut report);
        }

        let expected = money_at_start + nation.money_created - nation.money_destroyed;
        assert!((nation.total_money() - expected).abs() < 1e-6);
        assert!(nation.money_created > 0.0); // the companies did borrow
    }

    #[test]
    fn money_only_moves_through_the_central_bank_without_laws() {
        check_money_only_moves_through_the_central_bank(&Legislation::none(), 3);
    }

    #[test]
    fn money_only_moves_through_the_central_bank_with_the_default_laws() {
        let default_laws = laws(include_str!("../../laws/default.yaml"));
        check_money_only_moves_through_the_central_bank(&default_laws, 3);
    }
}
