//! The nation: its citizens, its companies, the State's treasury, and one day of life.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use rand::{Rng, rngs::StdRng, seq::IndexedRandom, seq::SliceRandom};

use super::accounts::{Accounts, Statistics};
use super::economy::{
    BREAD, BankAccount, Company, FIREWOOD, INPUT_STOCK_DAYS, MIN_MARGIN, PRICE_DOWN_REFUSED,
    WAGE_DOWN, WAGE_UP, WHEAT, spoils_overnight,
};
use super::finance::{BankCosts, Rates};
use super::genome::{GeneRng, Genome, Trait};
use super::people::{
    BREASTFEEDING_DAYS, COUPLE_CHANCE_PER_DAY, Citizen, GRIEF_PARENT, GRIEF_PARTNER_OR_CHILD,
    Gender, Hunger, MEANS_SAVINGS_DAYS, PLEASURES, PREGNANCY_DAYS, Pregnancy, WOOD_PER_HOUSEHOLD,
    can_form_couple, daily_conception_chance, draw_tastes,
};
use crate::calendar::{DAYS_PER_YEAR, Day, WINTER_LENGTH, is_winter};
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
    /// Yearly interest rates of the central bank (set in `main.rs`) and of the bank,
    /// which follow what lending costs it (see finance.rs)
    pub rates: Rates,
    /// What lending costs the bank, on average over about a year
    pub bank_costs: BankCosts,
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
    /// Chance for the genes, apart from the world's (see genome.rs)
    pub gene_rng: GeneRng,
    /// The flows of the year so far, and the figures of the last year closed (see
    /// accounts.rs)
    pub accounts: Accounts,
    pub statistics: Statistics,
    /// The flows of the last years closed, for the demography (see `DEMOGRAPHY_YEARS`)
    pub past_years: VecDeque<Accounts>,
    /// What buyers wanted today of goods that nobody makes, by item: an entrepreneur may
    /// found the trade that makes them (see enterprise.rs). A citizen counts the most
    /// they would have had, a company what its plan uses in a day.
    pub unserved: BTreeMap<u32, f64>,
}

/// What happened during a period: a day, a year, the time between two lines of a log.
#[derive(Default)]
pub struct Report {
    pub births: u32,
    pub deaths: u32,
    /// Deaths from hunger: starved to death, or weakened by hunger when they died
    pub starved: u32,
    /// Deaths of citizens who were cold that day
    pub cold: u32,
    pub couples: u32,
    /// Dowries: what a parent gave a child who set up home
    pub dowries: u32,
    /// Evenings out: one for each citizen who treated themselves to a pleasure (beer at
    /// the inn, charcuterie)
    pub evenings: u32,
    /// Companies founded by citizens, and private companies closed for good
    pub founded: u32,
    pub closed: u32,
    /// Owners who left a company that could not pay them; companies taken over by an
    /// entrepreneur, merged into a public company, and kept as public companies by a law
    /// (see enterprise.rs)
    pub abandoned: u32,
    pub taken_over: u32,
    pub merged: u32,
    pub nationalized: u32,
    /// Raises granted to employees whose household no longer made ends meet, and
    /// employees who left because their company could not grant one
    pub raises: u32,
    pub resignations: u32,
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
        self.dowries += other.dowries;
        self.evenings += other.evenings;
        self.founded += other.founded;
        self.closed += other.closed;
        self.abandoned += other.abandoned;
        self.taken_over += other.taken_over;
        self.merged += other.merged;
        self.nationalized += other.nationalized;
        self.raises += other.raises;
        self.resignations += other.resignations;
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

    /// Adds a citizen of the given age (in years), with no known parents and a random
    /// genome.
    pub fn add_citizen(&mut self, age: u32, gender: Gender) {
        let id = self.new_id();
        let birth_day = self.day - age as Day * DAYS_PER_YEAR;
        let mut citizen = Citizen::new(id, birth_day, gender);
        citizen.genome = Genome::random(&mut self.gene_rng);
        citizen.tastes = draw_tastes(&mut self.gene_rng);
        citizen.happiness = citizen.base_happiness();
        self.citizens.push(citizen);
    }

    /// Adds a newborn, with the genome drawn at conception. A baby has no money of its own.
    pub fn add_child(&mut self, mother_id: u32, father_id: u32, genome: Genome, rng: &mut StdRng) {
        let id = self.new_id();
        let mut child = Citizen::new(id, self.day, Gender::random(rng));
        child.bank_account.balance = 0.0;
        child.mother_id = Some(mother_id);
        child.father_id = Some(father_id);
        child.genome = genome;
        child.tastes = draw_tastes(&mut self.gene_rng);
        child.happiness = child.base_happiness();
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

    /// The open companies that make this item.
    pub fn producers_of(&self, item: u32) -> Vec<usize> {
        (0..self.companies.len())
            .filter(|&c| !self.companies[c].closed && self.companies[c].output() == item)
            .collect()
    }

    /// The open companies that sell this item: as what they make, or as their by-product
    /// (the mills' bran).
    pub(super) fn sellers_of(&self, item: u32) -> Vec<usize> {
        let sells =
            |company: &Company| company.output() == item || company.byproduct() == Some(item);
        (0..self.companies.len())
            .filter(|&c| !self.companies[c].closed && sells(&self.companies[c]))
            .collect()
    }

    /// The companies that sell this item, cheapest first. Those that ask about the same
    /// price as the cheapest (see `SAME_PRICE`) come first, in random order.
    fn sellers_by_price(&self, item: u32, rng: &mut StdRng) -> Vec<usize> {
        let price = |seller: usize| self.companies[seller].price_of(item);
        let mut sellers = self.sellers_of(item);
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
    /// does not count); if none plans anything, the lowest price. A by-product counts
    /// with the plan of its maker's main output.
    pub fn prices(&self) -> HashMap<u32, f64> {
        // For each item: the sum of price × plan, the sum of plans, the lowest price
        let mut sums: HashMap<u32, (f64, f64, f64)> = HashMap::new();
        let mut add = |item: u32, price: f64, plan: f64| {
            let sum = sums.entry(item).or_insert((0.0, 0.0, f64::INFINITY));
            sum.0 += price * plan;
            sum.1 += plan;
            sum.2 = sum.2.min(price);
        };
        let selling = |company: &&Company| !company.is_bank() && !company.closed;
        for company in self.companies.iter().filter(selling) {
            add(company.output(), company.price, company.planned_output);
            if let Some(item) = company.byproduct() {
                add(item, company.byproduct_market.price, company.planned_output);
            }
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

    /// The price of bread today, as the citizens see it (0 without a bakery).
    pub fn bread_price(&self) -> f64 {
        self.prices().get(&BREAD).copied().unwrap_or(0.0)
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

    /// The average of a trait over the citizens, from -1 to +1 (0 with nobody left). It is
    /// also 2 × the frequency of the trait's alleles up, minus 1.
    pub fn trait_average(&self, t: Trait) -> f64 {
        if self.citizens.is_empty() {
            return 0.0;
        }
        let total: f64 = self.citizens.iter().map(|c| c.genome.trait_value(t)).sum();
        total / self.citizens.len() as f64
    }

    /// The average happiness of the adults for whom the test is true (0 if there are none).
    /// With every adult, it is the poll that the laws read as `nation.happiness`.
    pub fn adults_happiness(&self, test: impl Fn(&Citizen) -> bool) -> f64 {
        let today = self.day;
        let happiness: Vec<f64> = self
            .citizens
            .iter()
            .filter(|&c| c.is_adult(today) && test(c))
            .map(|c| c.happiness)
            .collect();
        if happiness.is_empty() {
            return 0.0;
        }
        happiness.iter().sum::<f64>() / happiness.len() as f64
    }

    /// The share of citizens for whom the test is true, from 0 to 1 (0 with nobody left).
    pub fn share_of_citizens(&self, test: impl Fn(&Citizen) -> bool) -> f64 {
        if self.citizens.is_empty() {
            return 0.0;
        }
        let count = self.citizens.iter().filter(|&c| test(c)).count();
        count as f64 / self.citizens.len() as f64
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
        let companies_at_dawn = self.companies.len();
        let open_at_dawn = self.open_companies();

        // Work
        let today = self.day;
        for company in &mut self.companies {
            company.start_day(today);
        }
        self.unserved.clear();
        for citizen in &mut self.citizens {
            citizen.age_other_income();
        }
        let (raises, resignations) = self.labor_market(legislation, rng);
        report.raises += raises;
        report.resignations += resignations;
        self.produce();
        self.buy_inputs(rng);
        let taxes = self.buy_bread(legislation, rng);
        report.add_law_payments(&taxes);
        let taxes = self.heat_homes(legislation, rng);
        report.add_law_payments(&taxes);
        let (taxes, evenings) = self.go_out(legislation, rng);
        report.add_law_payments(&taxes);
        report.evenings += evenings;

        // Evening: what the companies owe (wages, then interest), their prices and
        // plans for tomorrow, then what they pay back on their debts and the bank's
        // rates for tomorrow (see finance.rs), and the owners' share of the private
        // companies' profits (see enterprise.rs)
        let abandoned = self.pay_wages(legislation);
        report.abandoned += abandoned;
        self.accounts.failures += f64::from(abandoned);
        self.pay_interest();
        self.close_day();
        self.repay_debts();
        self.check_bankruptcies();
        self.set_bank_rates();
        self.pay_owners();

        // The laws: taxes, benefits, dividends... whatever the law file says
        let moved = legislation.apply_payments(self);
        report.add_law_payments(&moved);
        self.cap_prices(legislation);
        self.state_interest();

        // Life and death
        report.births += self.give_births(rng);
        self.conceive(rng);
        let (couples, dowries) = self.form_couples(rng);
        report.couples += couples;
        report.dowries += dowries;
        let (deaths, starved, cold) = self.deaths(rng);
        report.deaths += deaths;
        report.starved += starved;
        report.cold += cold;

        // Entrepreneurs found companies or take over those without owner, and those
        // that waited in vain merge, become public or close (see enterprise.rs)
        report.taken_over += self.found_companies(rng);
        let (merged, nationalized) = self.settle_ownerless_companies(legislation);
        report.merged += merged;
        report.nationalized += nationalized;
        let founded = self.companies.len() - companies_at_dawn;
        report.founded += founded as u32;
        self.accounts.founded += founded as f64;
        let gone = open_at_dawn + founded - self.open_companies();
        report.closed += gone as u32 - merged;

        // How the day went (an indicator: it changes no behaviour yet)
        self.update_happiness();

        // The statistics: the day counts in the year, and the last day closes it
        self.observe_day();
        if (self.day + 1) % DAYS_PER_YEAR == 0 {
            self.close_year();
        }
    }

    /// The labour market, every morning:
    /// 1. companies let go of the workers they no longer need, the most recent first,
    ///    when the law allows it;
    /// 2. an employee whose household no longer makes ends meet asks for a raise: the
    ///    company grants it if the worker still brings in more, otherwise they leave;
    /// 3. unemployed adults, in random order, take the best paid open job, and sign for
    ///    the wage it offers;
    /// 4. the wages offered move for tomorrow: up where a job seeker turned a job down
    ///    because it paid too little and nobody took it, down where people still look
    ///    for work, but never below what the company pays those already there. A
    ///    contract signed never moves down.
    ///
    /// Returns the raises granted, and the employees who left for want of one.
    fn labor_market(&mut self, legislation: &Legislation, rng: &mut StdRng) -> (u32, u32) {
        let today = self.day;
        let bread_price = self.bread_price();

        // Exhausted by hunger, a worker is too weak to work and leaves their job. An
        // owner who stops working in their company still owns it.
        for citizen in &mut self.citizens {
            if !citizen.can_work(today) {
                citizen.employer = None;
            }
        }

        // Nobody works for less than the price of a bread (a behaviour, not a law; most
        // ask for more, see `lowest_wage_accepted`), and a company offers at least the
        // legal floor of all its workers
        for c in 0..self.companies.len() {
            if self.companies[c].closed {
                continue;
            }
            let legal_minimum = self.legal_minimum_wage(legislation, c);
            let company = &mut self.companies[c];
            company.wage = company.wage.max(bread_price).max(legal_minimum);
        }
        let caps = self.wage_caps();

        // 1. Let go of extra workers, the most recent first, if the law allows it.
        //    A company may hire without money in hand: it pays in the evening, from its sales.
        let mut open_jobs = Vec::new();
        for c in 0..self.companies.len() {
            if self.companies[c].closed {
                open_jobs.push(0);
                continue;
            }
            let needed = self.companies[c].workers_needed(today);
            let owner = self.companies[c].owner;
            // The owner who works there is never let go
            let mut workers: Vec<usize> = (0..self.citizens.len())
                .filter(|&i| {
                    self.citizens[i].employer == Some(c) && Some(self.citizens[i].id) != owner
                })
                .collect();
            workers.sort_by_key(|&i| std::cmp::Reverse(self.citizens[i].hired_day));

            let mut extra = self.workers_of(c).saturating_sub(needed);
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

        // 2. An employee whose household no longer makes ends meet, or whose pay no longer
        //    buys a bread, asks for a raise (see `Citizen::raise_wanted`). The company
        //    grants it if the worker still brings in more than the wage asked; otherwise
        //    the worker leaves, and looks for a job that pays it.
        let (household_of, mut lacks) = self.household_shortfalls();
        let (mut raises, mut resignations) = (0, 0);
        for (i, &household) in household_of.iter().enumerate() {
            let Some(c) = self.citizens[i].employer else {
                continue;
            };
            let citizen = &self.citizens[i];
            if self.companies[c].owner == Some(citizen.id) {
                continue; // an owner has no contract
            }
            let pay = citizen.wage_today;
            let Some(wanted) = citizen.raise_wanted(bread_price, pay, lacks[household]) else {
                continue;
            };
            if wanted <= caps[c] {
                self.citizens[i].contract_wage = wanted;
                lacks[household] -= wanted - pay; // the others know it at once
                raises += 1;
            } else {
                self.citizens[i].employer = None;
                lacks[household] += pay;
                open_jobs[c] += 1;
                resignations += 1;
            }
        }

        // 3. Unemployed adults who look for work take the best paid open job, if it pays
        //    them enough for what their household lacks. A lazy citizen looks only once
        //    their savings run low.
        let mut seekers: Vec<usize> = (0..self.citizens.len())
            .filter(|&i| self.citizens[i].is_seeking_work(today, bread_price))
            .collect();
        seekers.shuffle(rng);
        let mut still_seeking = 0;
        let mut turned_down = vec![false; self.companies.len()];
        for i in seekers {
            let best_job = (0..self.companies.len())
                .filter(|&c| open_jobs[c] > 0)
                .max_by(|&a, &b| self.companies[a].wage.total_cmp(&self.companies[b].wage));
            let household = household_of[i];
            let accepted = self.citizens[i].lowest_wage_accepted(bread_price, lacks[household]);
            match best_job {
                Some(c) if self.companies[c].wage >= accepted => {
                    self.citizens[i].employer = Some(c);
                    self.citizens[i].hired_day = today;
                    self.citizens[i].contract_wage = self.companies[c].wage;
                    open_jobs[c] -= 1;
                    lacks[household] -= self.companies[c].wage; // the others know it at once
                }
                // The best open job pays them too little, and so do all the others: they
                // stay open, and their wages rise
                Some(_) => {
                    for c in 0..self.companies.len() {
                        turned_down[c] |= open_jobs[c] > 0;
                    }
                }
                None => still_seeking += 1,
            }
        }

        // 4. The wages offered move for tomorrow, but a company never offers more than
        //    what a worker brings in, nor a newcomer less than it pays the lowest paid of
        //    those already there: employers avoid paying a newcomer less than those who
        //    do the same work (internal equity)
        let mut lowest_contract = vec![f64::INFINITY; self.companies.len()];
        for citizen in &self.citizens {
            if let Some(c) = citizen.employer {
                if self.companies[c].owner != Some(citizen.id) {
                    lowest_contract[c] = lowest_contract[c].min(citizen.contract_wage);
                }
            }
        }
        for (c, company) in self.companies.iter_mut().enumerate() {
            // A job turned down rises only if it is still open: a company that found
            // someone else keeps its wage. A job nobody applied for keeps its wage too:
            // a higher one would bring nobody.
            if turned_down[c] && open_jobs[c] > 0 {
                company.wage *= WAGE_UP;
            } else if still_seeking > 0 {
                company.wage *= WAGE_DOWN;
            }
            if lowest_contract[c].is_finite() {
                company.wage = company.wage.max(lowest_contract[c]);
            }
            if caps[c] > 0.0 {
                company.wage = company.wage.min(caps[c]);
            }
        }
        (raises, resignations)
    }

    /// The most each company pays a worker: what a worker brings in at its price (see
    /// `Company::max_wage`). The bank, which makes nothing, pays no more than the best
    /// wage the others offer.
    fn wage_caps(&self) -> Vec<f64> {
        let prices = self.prices();
        let best_wage = self
            .companies
            .iter()
            .filter(|company| !company.is_bank() && !company.closed)
            .map(|company| company.wage)
            .fold(0.0, f64::max);
        self.companies
            .iter()
            .map(|company| {
                if company.is_bank() {
                    best_wage
                } else {
                    company.max_wage(&prices)
                }
            })
            .collect()
    }

    /// The household of each citizen (by position of the citizen), and what each household
    /// lacks a day: a bread for each member and the firewood of a winter spread over the
    /// year, less what comes in. What comes in is the wage of the members who have a job,
    /// and what they receive besides wages (see `Citizen::other_income`). Negative when
    /// more comes in than the household needs.
    pub(super) fn household_shortfalls(&self) -> (Vec<usize>, Vec<f64>) {
        let prices = self.prices();
        let bread = prices.get(&BREAD).copied().unwrap_or(0.0);
        let firewood = prices.get(&FIREWOOD).copied().unwrap_or(0.0);
        let heating = WOOD_PER_HOUSEHOLD * WINTER_LENGTH as f64 / DAYS_PER_YEAR as f64 * firewood;

        let households = self.households();
        let mut household_of = vec![0; self.citizens.len()];
        let mut lacks = Vec::with_capacity(households.len());
        for (household, members) in households.into_iter().enumerate() {
            let needs = bread * members.len() as f64 + heating;
            lacks.push(needs - self.income_of(&members));
            for i in members {
                household_of[i] = household;
            }
        }
        (household_of, lacks)
    }

    /// What each household has a day, per member: what comes in (see `income_of`), plus
    /// a month's share of its members' savings (`MEANS_SAVINGS_DAYS`). The household of
    /// each citizen (by position of the citizen), and the means of each household.
    pub(super) fn daily_means(&self) -> (Vec<usize>, Vec<f64>) {
        let households = self.households();
        let mut household_of = vec![0; self.citizens.len()];
        let mut means = Vec::with_capacity(households.len());
        for (household, members) in households.into_iter().enumerate() {
            let savings: f64 = members
                .iter()
                .map(|&i| self.citizens[i].bank_account.balance)
                .sum();
            let a_day = self.income_of(&members) + savings / MEANS_SAVINGS_DAYS;
            means.push(a_day / members.len() as f64);
            for i in members {
                household_of[i] = household;
            }
        }
        (household_of, means)
    }

    /// What comes in each day to these members of a household: the wage of those who
    /// have a job, and what they receive besides wages (see `Citizen::other_income`).
    fn income_of(&self, members: &[usize]) -> f64 {
        members
            .iter()
            .map(|&i| {
                let member = &self.citizens[i];
                let wage = if member.employer.is_some() {
                    member.wage_today
                } else {
                    0.0
                };
                wage + member.other_income
            })
            .sum()
    }

    /// The wage floor the law sets for every worker of this company: the lowest of their
    /// floors (0 without law). A company without workers looks at the floor of the adults
    /// it could hire, so that its costs and prices count the wage it will really pay.
    /// A worker with a higher floor, such as a senior one, gets it on payday.
    fn legal_minimum_wage(&self, legislation: &Legislation, company: usize) -> f64 {
        let payer = EntityRef::Company(company);
        let today = self.day;
        let owner = self.companies[company].owner;
        let is_employee = |c: &Citizen| c.employer == Some(company) && Some(c.id) != owner;
        let has_workers = self.citizens.iter().any(is_employee);
        let floors = self.citizens.iter().filter_map(|citizen| {
            let person = EntityRef::Citizen(citizen.id);
            if has_workers && is_employee(citizen) {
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
            if self.companies[c].closed {
                continue;
            }
            let workers = self.workers_of(c);
            self.companies[c].start_batches(today, workers);
            self.companies[c].finish_batches(today);
        }
    }

    /// Each company buys the inputs it needs for the next few days of work, in whole
    /// batches: from the cheapest seller that has some, then from the next one. If all
    /// are sold out, the cheapest one notes the missed sale, so that it makes more. If
    /// nobody makes an input, what the company's plan uses of it in a day is noted, for
    /// the entrepreneurs.
    fn buy_inputs(&mut self, rng: &mut StdRng) {
        for buyer in 0..self.companies.len() {
            let recipe = self.companies[buyer].recipe().clone();
            let batches = if recipe.season.is_some() {
                // A farm buys, in its season, the seed of all the land it has not sown
                self.companies[buyer].batches_wanted(self.day) as f64
            } else {
                let planned = self.companies[buyer].planned_output * INPUT_STOCK_DAYS;
                (planned / recipe.net_output()).ceil()
            };

            for (item, qty) in &recipe.inputs {
                // Not from ourselves: our own seed or sourdough is not bought
                let sellers: Vec<usize> = self
                    .sellers_by_price(*item, rng)
                    .into_iter()
                    .filter(|&seller| seller != buyer)
                    .collect();
                let mut need = qty * batches - self.companies[buyer].inventory.get(*item);
                if sellers.is_empty() && need > 0.0 {
                    let per_day = qty * self.companies[buyer].planned_output / recipe.net_output();
                    *self.unserved.entry(*item).or_insert(0.0) += per_day;
                    continue;
                }
                for &seller in &sellers {
                    if need > 0.0 && self.companies[seller].for_sale_of(*item) > 0.0 {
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
        let price = self.companies[seller].price_of(item);
        let cost = wanted.min(self.companies[seller].for_sale_of(item)) * price;
        let lacking = cost - self.companies[buyer].bank_account.balance;
        if lacking > 0.0 {
            self.lend(buyer, lacking);
        }

        // Rust cannot lend two companies of the same list at once:
        // we take the buyer's money out for the sale, then put it back.
        let mut wallet = std::mem::take(&mut self.companies[buyer].bank_account);
        let affordable = (wallet.balance / price).floor();
        let seller = &mut self.companies[seller];
        let bought = if item == seller.output() {
            seller.sell(wanted.min(affordable), &mut wallet, f64::INFINITY)
        } else {
            seller.sell_byproduct(wanted.min(affordable), &mut wallet)
        };
        self.companies[buyer].bank_account = wallet;
        self.companies[buyer].inventory.add(item, bought);
        self.companies[buyer].work_cost += bought * price; // what its goods will cost
        if item == WHEAT {
            self.accounts.wheat_bought += bought;
        }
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
    /// After an evening of charcuterie, they buy only the part of a bread still missing.
    /// Returns the sales taxes collected, law by law.
    fn buy_bread(&mut self, legislation: &Legislation, rng: &mut StdRng) -> Vec<f64> {
        let bakeries = self.sellers_by_price(BREAD, rng);
        let index_by_id = self.index_by_id();
        let (household_of, means) = self.daily_means();

        // The tax the law adds to the price of a bread today (a VAT), law by law,
        // at each bakery
        let taxes: Vec<Vec<f64>> = bakeries
            .iter()
            .map(|&bakery| legislation.sales_taxes(self, EntityRef::Company(bakery)))
            .collect();
        let mut collected = vec![0.0; legislation.laws.len()];

        for index in random_order(self.citizens.len(), rng) {
            let eater = &self.citizens[index];
            let payer = self.payer_index(index, &index_by_id);
            // A hungry citizen pays any price they can afford. Otherwise, the one who pays
            // decides, out of what the household has a day
            let max_price = if eater.is_hungry() {
                f64::INFINITY
            } else {
                self.citizens[payer].max_bread_price(means[household_of[index]])
            };

            let wanted = eater.bread_wanted();
            let mut sold = 0.0;
            let shop = if wanted > 0.0 {
                self.shop_for(&bakeries, rng)
            } else {
                None
            };
            if let Some(shop) = shop {
                let tax: f64 = taxes[shop].iter().sum();
                let price = self.companies[bakeries[shop]].price + tax;
                sold = self.companies[bakeries[shop]].sell_taxed(
                    wanted,
                    &mut self.citizens[payer].bank_account,
                    max_price,
                    tax,
                    &mut self.treasury,
                );
                for (total, tax) in collected.iter_mut().zip(&taxes[shop]) {
                    *total += tax * sold;
                }
                self.accounts.count_purchase(BREAD, sold, price, tax);
            }
            self.citizens[index].live_one_day(sold);
        }
        collected
    }

    /// The id of the head of this citizen's household. A household is an adult, their
    /// partner, and their children who are not adults yet. In a couple, the head is the
    /// one with the smaller id. A child lives with their mother, or else their father;
    /// an orphan child lives alone.
    pub(super) fn household_head(&self, index: usize, index_by_id: &HashMap<u32, usize>) -> u32 {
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

        // The households, in the order of their head's id, then shuffled
        let mut households = self.households();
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
                let price = self.companies[sawmills[shop]].price + tax;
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
                self.accounts.count_purchase(FIREWOOD, sold, price, tax);
            }
            for member in members {
                self.citizens[member].cold = sold < WOOD_PER_HOUSEHOLD;
            }
        }
        collected
    }

    /// In the evening, every adult with an outing budget treats themselves to a pleasure,
    /// in random order. Each one lines up the pleasures in an order drawn for the evening,
    /// and takes the first one for sale whose least (a demi of beer, 50 g of charcuterie)
    /// the budget pays: as much as the budget pays, up to the most of it. A pleasure that
    /// nobody makes is noted, for the entrepreneurs (see enterprise.rs). Charcuterie feeds:
    /// it counts in the next day's food. Children stay home, and so do the stingy. Returns
    /// the sales taxes collected, law by law, and the number of evenings out.
    fn go_out(&mut self, legislation: &Legislation, rng: &mut StdRng) -> (Vec<f64>, u32) {
        for citizen in &mut self.citizens {
            citizen.went_out = false;
        }
        let today = self.day;
        let bread_price = self.bread_price();

        // For each pleasure, its sellers, and the tax the law adds to the price of a unit at
        // each of them today, law by law
        let mut sellers = Vec::new();
        let mut taxes: Vec<Vec<Vec<f64>>> = Vec::new();
        for pleasure in &PLEASURES {
            let shops = self.sellers_by_price(pleasure.item, rng);
            taxes.push(
                shops
                    .iter()
                    .map(|&shop| legislation.sales_taxes(self, EntityRef::Company(shop)))
                    .collect(),
            );
            sellers.push(shops);
        }
        let mut collected = vec![0.0; legislation.laws.len()];
        let mut evenings = 0;
        let to_settle = self.children_to_settle();

        for index in random_order(self.citizens.len(), rng) {
            let citizen = &self.citizens[index];
            let children = to_settle.get(&citizen.id).copied().unwrap_or(0);
            let budget = citizen.outing_budget(bread_price, children);
            if !citizen.is_adult(today) || budget <= 0.0 {
                continue;
            }
            for p in citizen.evening_wishes(rng) {
                let pleasure = &PLEASURES[p];
                let Some(shop) = self.shop_for(&sellers[p], rng) else {
                    // Nobody makes it: an entrepreneur may see who wanted it
                    *self.unserved.entry(pleasure.item).or_insert(0.0) += pleasure.most;
                    continue;
                };
                let tax: f64 = taxes[p][shop].iter().sum();
                let seller = sellers[p][shop];
                let price = self.companies[seller].price + tax;
                // As much as the budget pays, up to the most of it. A budget that does not
                // pay the least finds it too expensive.
                let sold = self.companies[seller].sell_taxed(
                    (budget / price).min(pleasure.most),
                    &mut self.citizens[index].bank_account,
                    budget / pleasure.least,
                    tax,
                    &mut self.treasury,
                );
                for (total, tax) in collected.iter_mut().zip(&taxes[p][shop]) {
                    *total += tax * sold;
                }
                self.accounts
                    .count_purchase(pleasure.item, sold, price, tax);
                if sold > 0.0 {
                    let citizen = &mut self.citizens[index];
                    citizen.went_out = true;
                    citizen.evening_food += sold * pleasure.food_days;
                    evenings += 1;
                    break;
                }
            }
        }
        (collected, evenings)
    }

    /// Evening: unsold bread is thrown away, then each company counts what it paid out
    /// today and adjusts its price and plan.
    fn close_day(&mut self) {
        let today = self.day;
        let prices = self.prices();
        // How many open companies make each item: a company with rivals competes on price
        let mut makers: HashMap<u32, usize> = HashMap::new();
        for company in self.companies.iter().filter(|company| !company.closed) {
            *makers.entry(company.output()).or_default() += 1;
        }
        let mut wages = vec![0.0; self.companies.len()];
        let mut paid = vec![0; self.companies.len()];
        for citizen in &self.citizens {
            if let Some(c) = citizen.employer {
                wages[c] += citizen.wage_today;
                if citizen.wage_today > 0.0 {
                    paid[c] += 1;
                }
            }
        }
        for (c, company) in self.companies.iter_mut().enumerate() {
            if company.is_bank() || company.closed {
                continue; // the bank sells no goods, a closed company neither: no price, no plan
            }
            let left = company.for_sale();
            let output = company.output();
            if spoils_overnight(output) {
                company.inventory.stock.insert(output, 0.0);
                company.profit -= company.stock_cost; // thrown away: what it cost is lost
                company.stock_cost = 0.0;
            }
            // What a unit costs at today's prices, with the wage it paid on average today
            // (the one it offers if it paid nobody)
            let wage = if paid[c] > 0 {
                wages[c] / paid[c] as f64
            } else {
                company.wage
            };
            let unit_cost = company.recipe().unit_cost(&prices, wage);
            // A loan paid back is no cost: the money borrowed was counted when it was spent
            let paid_today = wages[c] + company.interest_per_day();
            company.count_costs(paid_today);
            let has_rivals = makers[&output] > 1;
            company.adjust_market(today, left, unit_cost, has_rivals);
        }
        self.compete();
    }

    /// Competition: a company that saw no customer today while a rival making the
    /// same thing sold lowers its price, to win them back.
    fn compete(&mut self) {
        for c in 0..self.companies.len() {
            let company = &self.companies[c];
            if company.closed {
                continue;
            }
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

    /// Each employee gets the wage of their contract, and at least what the law requires
    /// that day: the law raises the pay, not the contract. The company pays it all. An
    /// owner who works in their own company pays themselves the wage it offers; the
    /// law's floor is for the employees.
    /// A company short of money borrows what it lacks, as far as the bank lends. If it
    /// still cannot pay, the worker quits. The owner works on unpaid while their savings
    /// last; in need, they leave the company to look for a job (see enterprise.rs).
    /// Returns the number of owners who left their company.
    fn pay_wages(&mut self, legislation: &Legislation) -> u32 {
        for citizen in &mut self.citizens {
            citizen.wage_today = 0.0;
        }
        for company in &mut self.companies {
            company.wage_bill = 0.0;
        }
        let bread_price = self.bread_price();
        let mut abandoned = 0;

        for i in 0..self.citizens.len() {
            if let Some(c) = self.citizens[i].employer {
                let is_owner = self.companies[c].owner == Some(self.citizens[i].id);
                let wage = if is_owner {
                    self.companies[c].wage
                } else {
                    let worker = EntityRef::Citizen(self.citizens[i].id);
                    let legal_minimum =
                        legislation.minimum_payment(self, EntityRef::Company(c), worker);
                    self.citizens[i].contract_wage.max(legal_minimum)
                };
                self.companies[c].wage_bill += wage;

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
                    self.citizens[i].income += paid;
                    self.accounts.wages += paid;
                } else if !is_owner {
                    self.citizens[i].employer = None; // not paid: quits
                } else if self.citizens[i].is_in_need(bread_price) {
                    self.leave_company(i, c);
                    abandoned += 1;
                }
            }
        }
        abandoned
    }

    /// Pregnancies that reach their term give a baby. Returns the number of births.
    fn give_births(&mut self, rng: &mut StdRng) -> u32 {
        let today = self.day;
        let mut parents = Vec::new();

        for woman in &mut self.citizens {
            if let Some(pregnancy) = woman.pregnancy {
                if pregnancy.due_day <= today {
                    self.accounts.count_birth(woman.age(today));
                    parents.push((woman.id, pregnancy.father_id, pregnancy.child_genome));
                    woman.pregnancy = None;
                    woman.fertile_from_day = today + BREASTFEEDING_DAYS;
                }
            }
        }

        for &(mother_id, father_id, genome) in &parents {
            self.add_child(mother_id, father_id, genome, rng);
        }
        parents.len() as u32
    }

    /// Women in a couple may get pregnant. The child's genome is drawn then, from both
    /// parents. Returns the number of new pregnancies.
    fn conceive(&mut self, rng: &mut StdRng) -> u32 {
        let today = self.day;
        let mut conceptions = Vec::new(); // (the mother's position, the father's id)

        for (index, woman) in self.citizens.iter().enumerate() {
            // A woman thinned by hunger no longer conceives
            let available = woman.gender == Gender::Female
                && woman.pregnancy.is_none()
                && today >= woman.fertile_from_day
                && woman.hunger(today) < Hunger::Thin;

            if let Some(father_id) = woman.partner_id {
                if available && rng.random_bool(daily_conception_chance(woman.age(today))) {
                    conceptions.push((index, father_id));
                }
            }
        }

        for &(mother, father_id) in &conceptions {
            // A partner is alive: a death leaves the other one single (see `bury`)
            let father = self.citizens.iter().find(|c| c.id == father_id).unwrap();
            let mother_genome = &self.citizens[mother].genome;
            let child_genome = Genome::child(mother_genome, &father.genome, &mut self.gene_rng);
            self.citizens[mother].pregnancy = Some(Pregnancy {
                father_id,
                due_day: today + PREGNANCY_DAYS,
                child_genome,
            });
        }
        conceptions.len() as u32
    }

    /// Single adults meet at random and may form a couple, if each has their savings cushion
    /// to set up a home, with the dowries their parents give them (see `can_form_couple`).
    /// Returns the number of new couples and of dowries given.
    fn form_couples(&mut self, rng: &mut StdRng) -> (u32, u32) {
        let today = self.day;
        let bread_price = self.bread_price();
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
        let mut to_settle = self.children_to_settle();
        let (mut count, mut dowries) = (0, 0);
        for (&w, &m) in women.iter().zip(men.iter()) {
            if !rng.random_bool(COUPLE_CHANCE_PER_DAY) {
                continue;
            }
            let gifts = [
                self.dowries_for(w, &to_settle, bread_price),
                self.dowries_for(m, &to_settle, bread_price),
            ];
            let given = gifts
                .each_ref()
                .map(|gifts| gifts.iter().map(|(_, d)| d).sum());
            let (woman, man) = (&self.citizens[w], &self.citizens[m]);
            if can_form_couple(woman, man, today, bread_price, given) {
                for (child, gifts) in [w, m].into_iter().zip(gifts) {
                    dowries += self.give_dowries(child, &gifts, &mut to_settle);
                }
                let woman_id = self.citizens[w].id;
                let man_id = self.citizens[m].id;
                if !self.citizens[w].partnered_before {
                    let age = (today - self.citizens[w].birth_day) as f64 / DAYS_PER_YEAR as f64;
                    self.accounts.count_first_union(age);
                }
                self.citizens[w].partnered_before = true;
                self.citizens[m].partnered_before = true;
                self.citizens[w].partner_id = Some(man_id);
                self.citizens[m].partner_id = Some(woman_id);
                count += 1;
            }
        }
        (count, dowries)
    }

    /// A law may cap what a company asks for its goods (`sells_at_most`): tomorrow's
    /// price stays under the ceiling, even below what the goods cost.
    fn cap_prices(&mut self, legislation: &Legislation) {
        for c in 0..self.companies.len() {
            if self.companies[c].closed || self.companies[c].is_bank() {
                continue;
            }
            if let Some(ceiling) = legislation.price_ceiling(self, EntityRef::Company(c)) {
                let company = &mut self.companies[c];
                company.price = company.price.min(ceiling);
            }
        }
    }

    /// The children each citizen still has to settle, by parent id: their living
    /// children who never formed a couple. A parent puts aside part of their dowry (see
    /// `Citizen::reserve`).
    pub(super) fn children_to_settle(&self) -> HashMap<u32, usize> {
        let mut children = HashMap::new();
        for citizen in self.citizens.iter().filter(|c| !c.partnered_before) {
            for parent in [citizen.mother_id, citizen.father_id].into_iter().flatten() {
                *children.entry(parent).or_insert(0) += 1;
            }
        }
        children
    }

    /// The dowries the living parents of a child would give if the child set up home
    /// today: each parent's index and the amount (see `Citizen::dowry`).
    fn dowries_for(
        &self,
        child: usize,
        to_settle: &HashMap<u32, usize>,
        bread_price: f64,
    ) -> Vec<(usize, f64)> {
        let child = &self.citizens[child];
        [child.mother_id, child.father_id]
            .into_iter()
            .flatten()
            .filter_map(|id| self.citizens.iter().position(|c| c.id == id))
            .map(|parent| {
                let parent_id = self.citizens[parent].id;
                let children = to_settle.get(&parent_id).copied().unwrap_or(0);
                (parent, self.citizens[parent].dowry(bread_price, children))
            })
            .collect()
    }

    /// The parents give the child who sets up home their dowries, and have one child
    /// fewer to settle. Returns the number of dowries given.
    fn give_dowries(
        &mut self,
        child: usize,
        gifts: &[(usize, f64)],
        to_settle: &mut HashMap<u32, usize>,
    ) -> u32 {
        let mut given = 0;
        for &(parent, dowry) in gifts {
            if let Some(children) = to_settle.get_mut(&self.citizens[parent].id) {
                *children = children.saturating_sub(1);
            }
            if dowry > 0.0 {
                self.citizens[parent].bank_account.balance -= dowry;
                self.citizens[child].bank_account.balance += dowry;
                given += 1;
            }
        }
        given
    }

    /// Deaths from age, illness, hunger and cold. A body weakened by hunger dies more
    /// easily, and one whose reserve is used up dies.
    /// Returns (all deaths, deaths from hunger, deaths of citizens who were cold).
    fn deaths(&mut self, rng: &mut StdRng) -> (u32, u32, u32) {
        let today = self.day;
        let mut dead_ids = Vec::new();
        let mut starved = 0;
        let mut cold = 0;

        for citizen in &self.citizens {
            let hunger = citizen.hunger(today);
            if hunger == Hunger::Starved {
                dead_ids.push(citizen.id);
                self.accounts.count_death(citizen.age(today));
                starved += 1;
            } else if rng.random_bool(citizen.death_chance_today(today)) {
                dead_ids.push(citizen.id);
                self.accounts.count_death(citizen.age(today));
                if hunger >= Hunger::Weak {
                    starved += 1; // hunger weakened them
                }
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

    /// Every evening, each citizen's happiness moves towards how their day went.
    fn update_happiness(&mut self) {
        let today = self.day;
        let bread_price = self.bread_price();
        let parents: HashSet<u32> = self
            .citizens
            .iter()
            .flat_map(|c| [c.mother_id, c.father_id])
            .flatten()
            .collect();
        for citizen in &mut self.citizens {
            let has_child = parents.contains(&citizen.id);
            let score = citizen.daily_score(today, bread_price, has_child);
            citizen.update_happiness(score);
        }
    }

    /// The close relatives of the dead start grieving: their partner and their parents
    /// more than their children.
    fn mourn(&mut self, dead: &Citizen) {
        for citizen in &mut self.citizens {
            let lost_partner = dead.partner_id == Some(citizen.id);
            let lost_child =
                dead.mother_id == Some(citizen.id) || dead.father_id == Some(citizen.id);
            let lost_parent =
                citizen.mother_id == Some(dead.id) || citizen.father_id == Some(dead.id);
            if lost_partner || lost_child {
                citizen.grief += GRIEF_PARTNER_OR_CHILD;
            } else if lost_parent {
                citizen.grief += GRIEF_PARENT;
            }
        }
    }

    /// Removes a dead citizen, whose close relatives grieve. Their company, if they own
    /// one, passes to an heir (see `pass_on_companies`). The partner inherits the money,
    /// otherwise the children share. With no heir, the money goes to the State, so that
    /// none is lost.
    fn bury(&mut self, id: u32) {
        let index = self.citizens.iter().position(|c| c.id == id).unwrap();
        let dead = self.citizens.remove(index);
        self.mourn(&dead);
        self.pass_on_companies(&dead);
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
        BEER, BRAN, CHARCUTERIE, COMPANY_START_MONEY, FLOUR, Factory, LOGS, PORK, Recipe, SALT,
        START_WAGE, WATER, WHEAT,
    };
    use crate::world::finance::{Loan, Rates};
    use crate::world::people::{FOOD_RESERVE_DAYS, MAX_CHARCUTERIE_PER_EVENING};
    use crate::world::start::create_nation;
    use crate::world::trades::{charcuterie, pig_farm};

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

    /// Test inn: beer at 0.5 a litre, brewed from wheat and water, with 10 L in its cellar.
    fn inn_company() -> Company {
        let recipe = Recipe {
            inputs: vec![(WHEAT, 5.0), (WATER, 25.0)],
            outputs: vec![(BEER, 20.0)],
            labor: 2.1,
            days: 7,
            season: None,
        };
        let mut inn = Company::new(
            Factory {
                name: "inn".to_string(),
                recipes: vec![recipe],
            },
            0.5,
            20.0,
        );
        inn.inventory.add(BEER, 10.0);
        inn
    }

    /// Gives the test bakery water and flour for 100 breads.
    fn stock_the_bakery(nation: &mut Nation) {
        nation.companies[0].inventory.add(WATER, 100.0);
        nation.companies[0].inventory.add(FLOUR, 100.0);
    }

    /// The citizen at `index` works for company `c` under a contract that pays `wage`,
    /// and was paid it yesterday.
    fn hire(nation: &mut Nation, index: usize, c: usize, wage: f64) {
        let citizen = &mut nation.citizens[index];
        citizen.employer = Some(c);
        citizen.contract_wage = wage;
        citizen.wage_today = wage;
    }

    /// A hard worker (+1 on Work), average on the other traits: takes a job that pays a
    /// bread, and buys bread up to 1.75.
    fn hard_worker() -> Genome {
        Genome::default().with_trait(Trait::Work, true)
    }

    /// Nation on day 0 with one couple of hard workers aged 25, ids 1 (woman) and 2 (man),
    /// and a bakery.
    fn nation_with_couple() -> Nation {
        let mut nation = Nation::new(1, "Test");
        nation.add_citizen(25, Gender::Female);
        nation.add_citizen(25, Gender::Male);
        for citizen in &mut nation.citizens {
            citizen.genome = hard_worker();
            citizen.happiness = citizen.base_happiness();
        }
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
    fn a_job_nobody_applies_for_keeps_its_wage() {
        let mut nation = nation_with_couple();
        nation.citizens.clear(); // nobody to hire
        nation.companies.push(water_company());

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.companies[1].wage, START_WAGE);
    }

    #[test]
    fn a_job_turned_down_for_its_wage_pays_more() {
        let mut nation = nation_with_couple();
        for citizen in &mut nation.citizens {
            citizen.genome = Genome::default(); // asks 1.5 breads a day, and has savings
        }
        nation.companies.push(water_company()); // pays a bread

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.workers_of(1), 0);
        assert_eq!(nation.companies[1].wage, START_WAGE * WAGE_UP);
    }

    #[test]
    fn a_household_lacks_its_bread_and_winter_wood_less_what_comes_in() {
        let mut nation = nation_with_couple(); // bread at 1.0
        nation.companies.push(sawmill_company()); // firewood at 0.02 a kg
        for age in [5, 8] {
            nation.add_citizen(age, Gender::Female);
            let child = nation.citizens.len() - 1;
            nation.citizens[child].mother_id = Some(1);
            nation.citizens[child].other_income = 1.0; // a bread a day from a law
        }
        nation.citizens[1].employer = Some(0);
        nation.citizens[1].wage_today = 2.0;

        let (household_of, lacks) = nation.household_shortfalls();

        assert!(household_of.iter().all(|&h| h == household_of[0])); // one household
        let heating = 15.0 * 151.0 / 365.0 * 0.02; // a winter of wood, spread over the year
        let expected = 4.0 + heating - 2.0 - 2.0;
        assert!((lacks[household_of[0]] - expected).abs() < 1e-9);
    }

    #[test]
    fn a_household_has_a_day_what_comes_in_and_a_month_of_its_savings_per_member() {
        let mut nation = nation_with_couple(); // two adults with 100 each
        hire(&mut nation, 1, 0, 2.0); // he earns 2 a day
        nation.citizens[0].other_income = 1.0; // she receives 1 a day from a law

        let (household_of, means) = nation.daily_means();

        assert_eq!(household_of[0], household_of[1]);
        let expected = (2.0 + 1.0 + 200.0 / 30.0) / 2.0;
        assert!((means[household_of[0]] - expected).abs() < 1e-12);
    }

    #[test]
    fn a_citizen_buys_bread_up_to_what_their_household_has_a_day() {
        // Two singles, each their own household, and bread at 1.0
        let mut nation = Nation::new(1, "Test");
        nation.add_citizen(30, Gender::Female);
        nation.add_citizen(30, Gender::Male);
        for citizen in &mut nation.citizens {
            citizen.genome = Genome::default(); // puts all of a day's means into bread
        }
        nation.companies.push(bread_company());
        nation.companies[0].inventory.add(BREAD, 10.0);
        // Nothing comes in. Her 15 saved make 0.5 a day: too little. His 300 make 10
        nation.citizens[0].bank_account.balance = 15.0;
        nation.citizens[1].bank_account.balance = 300.0;

        nation.buy_bread(&Legislation::none(), &mut rng());

        assert_eq!(nation.citizens[0].bank_account.balance, 15.0);
        assert_eq!(nation.citizens[1].bank_account.balance, 299.0);
    }

    #[test]
    fn a_citizen_whose_partner_works_settles_for_a_lower_wage() {
        let mut nation = nation_with_couple(); // the bakery pays 1.0: one bread
        stock_the_bakery(&mut nation);
        nation.citizens[0].genome = Genome::default(); // asks 1.5 times what is lacking
        // Her partner is lazy and has savings: he does not look for work
        nation.citizens[1].genome = Genome::default().with_trait(Trait::Work, false);
        nation.companies[0].wage = 1.5;
        nation.companies.push(water_company());

        // He has no job: the couple lacks two breads, and she asks for 3.0
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.citizens[0].employer, None);

        // He earns two breads a day at the well: the couple lacks nothing, and she asks
        // for 1.5
        hire(&mut nation, 1, 1, 2.0);
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.citizens[0].employer, Some(0));
    }

    #[test]
    fn a_job_turned_down_but_taken_by_another_seeker_keeps_its_wage() {
        let mut nation = nation_with_couple();
        for _ in 0..4 {
            nation.add_citizen(30, Gender::Male);
        }
        for citizen in &mut nation.citizens {
            citizen.genome = Genome::default(); // asks 1.5 breads a day, and has savings
        }
        nation.citizens[5].bank_account.balance = 5.0; // in need: takes a job that pays a bread
        nation.companies.push(water_company()); // one job, paying a bread

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.citizens[5].employer, Some(1));
        assert!(nation.companies[1].wage <= START_WAGE);
    }

    #[test]
    fn a_job_lasts_until_the_company_lets_the_worker_go() {
        let mut nation = nation_with_couple();
        stock_the_bakery(&mut nation);
        hire(&mut nation, 0, 0, 2.0);
        hire(&mut nation, 1, 0, 2.0);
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
        hire(&mut nation, 0, 0, 2.0);
        nation.citizens[0].hired_day = 90; // 10 days ago: protected
        hire(&mut nation, 1, 0, 2.0);
        nation.citizens[1].hired_day = 20; // 80 days ago: can be let go
        nation.companies[0].planned_output = 1.0; // needs only one

        nation.labor_market(&contract, &mut rng());

        assert_eq!(nation.citizens[0].employer, Some(0));
        assert_eq!(nation.citizens[1].employer, None);
    }

    #[test]
    fn a_law_caps_the_price_of_bread_at_what_it_costs_to_make_and_a_fifth() {
        let bread_tax = laws(
            "
            - law: taxe du pain
              rules:
                - entity: Company
                  makes: bread
                  sells_at_most: self.cost * 1.2
            ",
        );
        let mut nation = nation_with_couple(); // the bakery asks 1.0
        nation.companies[0].unit_cost = 0.5;
        nation.cap_prices(&bread_tax);
        assert!((nation.companies[0].price - 0.6).abs() < 1e-9);

        // Under the ceiling, the price is left as it is
        nation.companies[0].unit_cost = 1.0;
        nation.cap_prices(&bread_tax);
        assert!((nation.companies[0].price - 0.6).abs() < 1e-9);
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
        assert_eq!(nation.companies[0].wage_bill, 4.0); // what the laws see as its wages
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
        let mut nation = nation_with_couple(); // bread at 1.0
        nation.day = 400;
        hire(&mut nation, 0, 0, 1.0);
        nation.citizens[0].hired_day = 390; // 10 days
        hire(&mut nation, 1, 0, 1.0);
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
            citizen.genome = Genome::default().with_trait(Trait::Spending, true); // up to 3.75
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
    fn a_worker_the_company_cannot_pay_quits() {
        let mut nation = nation_with_couple(); // no bank: no loan
        hire(&mut nation, 0, 0, 1.0);
        hire(&mut nation, 1, 0, 1.0);
        nation.companies[0].bank_account.balance = 0.5; // less than a wage

        nation.pay_wages(&Legislation::none());

        assert_eq!(nation.citizens[0].employer, None);
        assert_eq!(nation.citizens[0].wage_today, 0.0);
        assert_eq!(nation.citizens[0].bank_account.balance, 100.0);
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
        hire(&mut nation, 0, 0, 2.0);
        hire(&mut nation, 1, 0, 2.0);
        nation.citizens[1].hired_day = -5; // hired before the woman
        nation.companies[0].planned_output = 0.0; // needs only the one who runs it

        nation.labor_market(&contract, &mut rng());

        assert_eq!(nation.citizens[0].employer, None); // the law does not protect bakers
        assert_eq!(nation.citizens[1].employer, Some(0));
    }

    #[test]
    fn a_job_seeker_turns_down_a_job_that_pays_too_little() {
        let mut nation = nation_with_couple(); // the bakery pays 1.0: one bread
        stock_the_bakery(&mut nation);
        for citizen in &mut nation.citizens {
            citizen.genome = Genome::default(); // asks 1.5 times what the household lacks
        }

        // Nothing comes in: the couple lacks two breads, and each asks for 3.0
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.workers_of(0), 0);

        nation.companies[0].wage = 2.9;
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.workers_of(0), 0);

        nation.companies[0].wage = 3.0;
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.workers_of(0), 2);
    }

    #[test]
    fn a_lazy_citizen_stays_home_while_their_savings_last() {
        let mut nation = nation_with_couple(); // 100 in savings each
        stock_the_bakery(&mut nation);
        nation.citizens[0].genome = Genome::default().with_trait(Trait::Work, false);

        nation.companies[0].wage = 2.0; // enough for both
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.citizens[0].employer, None); // the lazy woman stays home
        assert_eq!(nation.citizens[1].employer, Some(0));

        nation.citizens[0].bank_account.balance = 5.0; // under 10 breads
        nation.companies[0].wage = 2.0;
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.citizens[0].employer, Some(0));
    }

    #[test]
    fn every_company_keeps_one_worker() {
        let mut nation = nation_with_couple(); // the bakery has nothing to bake with
        nation.companies[0].wage = 2.0; // the two breads the couple lacks

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.workers_of(0), 1); // the one who runs it
    }

    // ---------- Competition ----------

    /// A nation of 40 citizens who accept any price up to 3.75, and two bakeries
    /// with 100 breads each, at these prices.
    fn two_bakeries(prices: [f64; 2]) -> Nation {
        let mut nation = Nation::new(1, "Test");
        for _ in 0..40 {
            nation.add_citizen(30, Gender::Female);
        }
        for citizen in &mut nation.citizens {
            citizen.genome = Genome::default().with_trait(Trait::Spending, true);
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
    fn a_daughter_short_of_savings_sets_up_home_with_the_dowries_of_her_parents() {
        let mut nation = nation_with_couple(); // ids 1 and 2, 100 in savings, bread at 1.0
        let mut rng = rng();
        nation.add_child(1, 2, Genome::default(), &mut rng); // id 3
        nation.add_citizen(25, Gender::Male); // id 4, a single man with 100 in savings
        let daughter = 2;
        nation.citizens[daughter].gender = Gender::Female;
        nation.citizens[daughter].birth_day = -20 * DAYS_PER_YEAR;
        nation.citizens[daughter].bank_account.balance = 20.0; // 10 breads short

        // Each parent put aside half of her dowry, 15 breads, above their own 30
        let to_settle = nation.children_to_settle();
        let gifts = nation.dowries_for(daughter, &to_settle, 1.0);
        assert_eq!(gifts.len(), 2);
        assert!(gifts.iter().all(|&(_, dowry)| (dowry - 15.0).abs() < 1e-9));

        // They meet one day, and the parents pay
        let mut days = 0;
        while nation.form_couples(&mut rng) != (1, 2) {
            days += 1;
            assert!(days < 10_000, "they never met");
        }
        assert_eq!(nation.citizens[daughter].partner_id, Some(4));
        assert!((nation.citizens[daughter].bank_account.balance - 50.0).abs() < 1e-9);
        assert!((nation.citizens[0].bank_account.balance - 85.0).abs() < 1e-9);
        assert!((nation.citizens[1].bank_account.balance - 85.0).abs() < 1e-9);
        assert!(nation.children_to_settle().is_empty()); // the daughter is settled
    }

    #[test]
    fn households_are_couples_with_their_children() {
        let mut rng = rng();
        let mut nation = nation_with_couple(); // ids 1 and 2
        nation.add_child(1, 2, Genome::default(), &mut rng); // id 3
        nation.add_citizen(30, Gender::Male); // id 4, single
        let index_by_id = nation.index_by_id();

        let heads: Vec<u32> = (0..4)
            .map(|index| nation.household_head(index, &index_by_id))
            .collect();

        assert_eq!(heads, vec![1, 1, 1, 4]);
    }

    #[test]
    fn a_household_buys_one_day_of_wood_for_all_its_members() {
        let mut nation = nation_with_couple(); // day 0: the 1st of January
        nation.add_child(1, 2, Genome::default(), &mut rng());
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

    #[test]
    fn an_owner_pays_themselves_the_company_wage_and_is_never_let_go() {
        let minimum_wage = laws(
            "
            - law: salaire minimum
              rules:
                - entity: Company
                  pays_at_least: 5
                  to: employees
            ",
        );
        let mut nation = nation_with_couple(); // the bakery is company 0
        nation.companies[0].owner = Some(1);
        nation.citizens[0].employer = Some(0);
        nation.citizens[1].employer = Some(0);

        nation.pay_wages(&minimum_wage);
        assert_eq!(nation.citizens[0].wage_today, 1.0); // the wage it offers: the floor is for employees
        assert_eq!(nation.citizens[1].wage_today, 5.0);

        // Without flour the bakery needs one person: the employee goes, even though the
        // owner came last
        nation.day = 10;
        nation.citizens[0].hired_day = 5;
        nation.labor_market(&Legislation::none(), &mut rng());
        assert_eq!(nation.citizens[0].employer, Some(0));
        assert_eq!(nation.citizens[1].employer, None);
    }

    #[test]
    fn an_owner_the_company_cannot_pay_works_on_then_leaves_it_once_in_need() {
        let mut nation = nation_with_couple(); // no bank: no loan; bread at 1.0
        nation.companies[0].owner = Some(1);
        nation.citizens[0].employer = Some(0);
        nation.companies[0].bank_account.balance = 0.5; // less than a wage

        // 100 put aside: she works on, unpaid
        assert_eq!(nation.pay_wages(&Legislation::none()), 0);
        assert_eq!(nation.citizens[0].wage_today, 0.0);
        assert_eq!(nation.citizens[0].employer, Some(0));
        assert_eq!(nation.companies[0].owner, Some(1));

        // Under 10 breads put aside: she leaves to look for a job, and the company waits
        // for a buyer
        nation.day = 3;
        nation.citizens[0].bank_account.balance = 9.0;
        assert_eq!(nation.pay_wages(&Legislation::none()), 1);
        assert_eq!(nation.citizens[0].employer, None);
        assert_eq!(nation.companies[0].owner, None);
        assert_eq!(nation.companies[0].ownerless_since, Some(3));
        assert!(nation.companies[0].is_private());
    }

    #[test]
    fn a_worker_exhausted_by_hunger_leaves_their_job_and_looks_for_none() {
        let mut nation = nation_with_couple();
        hire(&mut nation, 0, 0, 2.0);
        hire(&mut nation, 1, 0, 2.0);
        nation.citizens[1].food_reserve = -20.0; // 20 days of food missing: exhausted

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.citizens[0].employer, Some(0));
        assert_eq!(nation.citizens[1].employer, None);
    }

    #[test]
    fn a_newcomer_signs_for_the_wage_offered_that_day_and_is_paid_it() {
        let mut nation = nation_with_couple(); // bread at 1.0
        stock_the_bakery(&mut nation);
        nation.companies[0].planned_output = 1.0; // one job
        nation.companies[0].wage = 2.0;
        for citizen in &mut nation.citizens {
            citizen.bank_account.balance = 5.0; // in need: takes any job paid a bread
        }

        // One of them takes the job and signs for 2.0, whatever the wage offered tomorrow
        nation.labor_market(&Legislation::none(), &mut rng());
        let worker = (0..2)
            .find(|&i| nation.citizens[i].employer == Some(0))
            .unwrap();
        assert_eq!(nation.citizens[worker].contract_wage, 2.0);

        nation.companies[0].wage = 1.0;
        nation.pay_wages(&Legislation::none());
        assert_eq!(nation.citizens[worker].wage_today, 2.0);
    }

    #[test]
    fn a_company_never_offers_a_newcomer_less_than_it_pays_those_already_there() {
        let mut nation = nation_with_couple(); // bread at 1.0
        stock_the_bakery(&mut nation);
        nation.companies[0].planned_output = 1.0; // one job, hers
        nation.companies.push(water_company()); // one job, his
        hire(&mut nation, 0, 0, 1.2);
        hire(&mut nation, 1, 1, 1.5);
        nation.companies[1].wage = 1.5;
        nation.add_citizen(30, Gender::Male); // looks for work, and finds no job open
        nation.citizens[2].genome = hard_worker();

        nation.labor_market(&Legislation::none(), &mut rng());

        assert_eq!(nation.citizens[2].employer, None);
        assert_eq!(nation.companies[1].wage, 1.5); // it would have fallen by 0.5 %
    }

    #[test]
    fn an_employee_short_of_money_gets_a_raise_if_they_bring_in_more_and_leaves_otherwise() {
        let mut nation = nation_with_couple(); // hard workers, bread at 1.0
        // Her partner is lazy and has savings: he does not look for work
        nation.citizens[1].genome = Genome::default().with_trait(Trait::Work, false);
        nation.companies.push(water_company()); // a worker draws 10 L a day, sold 1.0 each
        hire(&mut nation, 0, 1, 1.0);

        // Her pay feeds one of the two: she asks for what they lack without it, 2.0, and
        // she brings in 10.0
        assert_eq!(
            nation.labor_market(&Legislation::none(), &mut rng()),
            (1, 0)
        );
        assert_eq!(nation.citizens[0].contract_wage, 2.0);
        assert_eq!(nation.citizens[0].employer, Some(1));

        // Water sells at 0.15: she brings in 1.5, and leaves. The jobs open pay too little
        hire(&mut nation, 0, 1, 1.0);
        nation.companies[1].wage = 1.0;
        nation.companies[1].price = 0.15;
        assert_eq!(
            nation.labor_market(&Legislation::none(), &mut rng()),
            (0, 1)
        );
        assert_eq!(nation.citizens[0].employer, None);
    }

    #[test]
    fn the_legal_minimum_raises_the_pay_of_the_day_but_not_the_contract() {
        let minimum_wage = laws(
            "
            - law: salaire minimum
              rules:
                - entity: Company
                  pays_at_least: price.bread * 2
                  to: employees
            ",
        );
        let mut nation = nation_with_couple(); // bread at 1.0
        hire(&mut nation, 0, 0, 1.5);

        nation.pay_wages(&minimum_wage);

        assert_eq!(nation.citizens[0].wage_today, 2.0);
        assert_eq!(nation.citizens[0].contract_wage, 1.5);
        // The company pays it all
        assert_eq!(
            nation.companies[0].bank_account.balance,
            COMPANY_START_MONEY - 2.0
        );
    }

    #[test]
    fn a_loan_paid_back_is_no_cost_only_its_interest_is() {
        let mut nation = nation_with_couple(); // nobody works at the bakery
        nation.rates = Rates {
            central_bank: 0.02,
            bank: 0.05,
            founding: 0.05,
        };
        let bakery = &mut nation.companies[0];
        bakery.debt = 365.0; // an instalment of 1 a day
        bakery.loans = vec![Loan::new(365.0, false, 0.05, 0, 0, 364.0)];
        assert!((bakery.instalments(0) - 1.0).abs() < 1e-9);

        nation.close_day();

        // A day of interest at 5 % a year on 365: 0.05
        assert!((nation.companies[0].work_cost - 0.05).abs() < 1e-9);
    }

    // ---------- Evenings at the inn ----------

    #[test]
    fn adults_drink_what_their_budget_pays_up_to_a_litre() {
        let mut nation = nation_with_couple(); // bread at 1.0
        nation.citizens[1].bank_account.balance = 60.0;
        nation.add_child(1, 2, Genome::default(), &mut rng());
        nation.citizens[2].bank_account.balance = 100.0;
        nation.companies.push(inn_company()); // beer at 0.5 a litre

        let (_, evenings) = nation.go_out(&Legislation::none(), &mut rng());

        // At 0 on Spending and Foresight, each spares 1 % of the savings above their
        // reserve: 30 breads, and 15 for their child. The woman's 0.55 would pay 1.1 L:
        // she stops at a litre. The man's 0.15 pays 0.3 L. The child stays home.
        assert_eq!(evenings, 2);
        let went_out: Vec<bool> = nation.citizens.iter().map(|c| c.went_out).collect();
        assert_eq!(went_out, [true, true, false]);
        assert!((nation.citizens[0].bank_account.balance - 99.5).abs() < 1e-9);
        assert!((nation.citizens[1].bank_account.balance - 59.85).abs() < 1e-9);
        assert!((nation.companies[1].inventory.get(BEER) - 8.7).abs() < 1e-9);
    }

    #[test]
    fn a_budget_that_does_not_pay_a_demi_finds_the_beer_too_expensive() {
        let mut nation = nation_with_couple(); // each spares 0.7 today
        nation.citizens[1].genome = Genome::default().with_trait(Trait::Spending, false);
        nation.companies.push(inn_company());
        nation.companies[1].price = 3.0; // a demi costs 0.75

        let (_, evenings) = nation.go_out(&Legislation::none(), &mut rng());

        assert_eq!(evenings, 0);
        // A sign to lower the price, but not from the stingy man, who spares nothing
        assert_eq!(nation.companies[1].last_refused, 1);
        for citizen in &nation.citizens {
            assert!(!citizen.went_out);
            assert_eq!(citizen.bank_account.balance, 100.0);
        }
    }

    #[test]
    fn an_adult_who_wants_what_nobody_sells_notes_it_and_takes_another_pleasure() {
        let mut nation = nation_with_couple(); // each spares about 0.7 an evening
        nation.companies.push(inn_company()); // beer, but nobody makes charcuterie
        nation.companies[1].inventory.add(BEER, 100.0);
        let mut rng = rng();

        for _ in 0..10 {
            let (_, evenings) = nation.go_out(&Legislation::none(), &mut rng);
            assert_eq!(evenings, 2); // they still go to the inn
        }
        // On the evenings when charcuterie came first, the 200 g each would have had are
        // noted, for the entrepreneurs
        let wished = nation.unserved[&CHARCUTERIE] / MAX_CHARCUTERIE_PER_EVENING;
        assert!(wished >= 1.0);
        assert!((wished - wished.round()).abs() < 1e-9);
    }

    #[test]
    fn an_evening_of_charcuterie_feeds_and_the_next_bread_is_smaller() {
        let mut nation = nation_with_couple(); // bread at 1.0; each spares 0.7 this evening
        let mut shop = Company::new(charcuterie(), 2.0, 1.0); // 2.0 a kilo
        shop.inventory.add(CHARCUTERIE, 10.0);
        nation.companies.push(shop);

        let (_, evenings) = nation.go_out(&Legislation::none(), &mut rng());

        // 0.7 would pay 350 g: each stops at 200 g, which feed 0.8 of a day
        assert_eq!(evenings, 2);
        assert!((nation.companies[1].inventory.get(CHARCUTERIE) - 9.6).abs() < 1e-9);
        assert!((nation.citizens[0].bank_account.balance - 99.6).abs() < 1e-9);
        assert!((nation.citizens[0].evening_food - 0.8).abs() < 1e-9);

        // The next morning, each buys a third of a bread, and is fed all the same
        nation.companies[0].inventory.add(BREAD, 10.0);
        nation.buy_bread(&Legislation::none(), &mut rng());
        assert!((nation.companies[0].inventory.get(BREAD) - (10.0 - 2.0 / 3.0)).abs() < 1e-9);
        for citizen in &nation.citizens {
            assert!(citizen.ate_today);
            assert_eq!(citizen.food_reserve, FOOD_RESERVE_DAYS);
        }
    }

    #[test]
    fn a_pig_farm_buys_the_bran_that_a_mill_sells_apart() {
        let mut nation = Nation::new(1, "Test");
        let recipe = Recipe {
            inputs: vec![(WHEAT, 500.0)],
            outputs: vec![(FLOUR, 390.0), (BRAN, 100.0)],
            labor: 1.0,
            days: 1,
            season: None,
        };
        let factory = Factory {
            name: "mill".to_string(),
            recipes: vec![recipe],
        };
        let mut mill = Company::new(factory, 0.6, 0.0);
        mill.byproduct_market.price = 0.1;
        mill.inventory.add(BRAN, 800.0);
        nation.companies.push(mill);
        let mut farm = Company::new(pig_farm(), 1.0, 10.0); // 10 kg of pork a day planned
        farm.inventory.add(WATER, 10_000.0);
        nation.companies.push(farm);

        nation.buy_inputs(&mut rng());

        // Three days of its plan, in whole pigs: one pig, 500 kg of bran at 0.1
        assert_eq!(nation.companies[1].inventory.get(BRAN), 500.0);
        assert_eq!(nation.companies[0].inventory.get(BRAN), 300.0);
        let money = |c: usize| nation.companies[c].bank_account.balance;
        assert!((money(0) - (COMPANY_START_MONEY + 50.0)).abs() < 1e-9);
        assert!((money(1) - (COMPANY_START_MONEY - 50.0)).abs() < 1e-9);
        assert_eq!(nation.prices()[&BRAN], 0.1);
    }

    #[test]
    fn a_company_that_finds_no_seller_for_an_input_notes_what_its_plan_uses_a_day() {
        let mut nation = Nation::new(1, "Test");
        nation.companies.push(Company::new(charcuterie(), 2.0, 7.0)); // 7 kg a day planned

        nation.buy_inputs(&mut rng());

        // Nobody raises pigs nor gathers salt: 7 kg of charcuterie a day take 10 kg of
        // pork and 600 g of salt
        assert!((nation.unserved[&PORK] - 10.0).abs() < 1e-9);
        assert!((nation.unserved[&SALT] - 0.6).abs() < 1e-9);
    }

    // ---------- Births ----------

    #[test]
    fn newborn_has_parents_age_zero_and_no_money() {
        let mut nation = nation_with_couple();
        nation.add_child(1, 2, Genome::default(), &mut rng());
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
            child_genome: Genome::default(),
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
            child_genome: Genome::default(),
        });
        nation.day = 9;

        assert_eq!(nation.give_births(&mut rng()), 0);
        assert_eq!(nation.citizens.len(), 2);
    }

    #[test]
    fn single_or_thin_women_do_not_conceive() {
        let mut rng = rng();
        let mut nation = nation_with_couple();
        nation.citizens[0].food_reserve = -4.0; // 4 days of food missing: thin
        nation.add_citizen(25, Gender::Female); // single

        for day in 0..2000 {
            nation.day = day;
            assert_eq!(nation.conceive(&mut rng), 0);
        }
    }

    #[test]
    fn woman_in_a_couple_ends_up_pregnant_even_when_hungry() {
        let mut rng = rng();
        let mut nation = nation_with_couple();
        nation.citizens[0].food_reserve = -3.0; // hungry, 3 days of food missing: not thin yet

        for day in 0..2000 {
            nation.day = day;
            nation.conceive(&mut rng);
        }

        let pregnancy = nation.citizens[0].pregnancy.expect("should be pregnant");
        assert_eq!(pregnancy.father_id, 2);
    }

    // ---------- Genes ----------

    #[test]
    fn a_child_is_conceived_with_half_of_the_genes_of_each_parent() {
        let mut rng = rng();
        let mut nation = nation_with_couple();
        nation.citizens[0].genome = Genome::uniform(true); // the mother: every allele up
        nation.citizens[1].genome = Genome::uniform(false); // the father: every allele down

        for day in 0..2000 {
            nation.day = day;
            nation.conceive(&mut rng);
        }

        // One allele up and one down in every gene: every trait at 0, unless a rare
        // mutation moved it by one step
        let pregnancy = nation.citizens[0].pregnancy.expect("should be pregnant");
        for t in Trait::ALL {
            assert!(pregnancy.child_genome.trait_value(t).abs() < 0.21);
        }
    }

    #[test]
    fn a_baby_has_the_genome_of_its_conception_even_if_its_father_died() {
        let mut nation = nation_with_couple();
        let genome = Genome::random(&mut GeneRng::new(7));
        nation.citizens[0].pregnancy = Some(Pregnancy {
            father_id: 2,
            due_day: 10,
            child_genome: genome,
        });
        nation.bury(2);
        nation.day = 10;

        nation.give_births(&mut rng());

        let baby = nation.citizens.last().unwrap();
        assert_eq!(baby.father_id, Some(2));
        assert_eq!(baby.genome, genome);
    }

    #[test]
    fn a_trait_is_averaged_over_all_the_citizens() {
        let mut nation = nation_with_couple();
        nation.citizens[0].genome = Genome::uniform(true); // every trait at +1
        nation.citizens[1].genome = Genome::default(); // every trait at 0

        assert_eq!(nation.trait_average(Trait::Daring), 0.5);
        assert_eq!(
            nation.share_of_citizens(|c| c.genome.is_high(Trait::Daring)),
            0.5
        );
        assert_eq!(
            nation.share_of_citizens(|c| c.genome.is_low(Trait::Daring)),
            0.0
        );
    }

    // ---------- Happiness ----------

    #[test]
    fn close_relatives_grieve_a_death() {
        let mut nation = nation_with_couple(); // ids 1 and 2
        nation.add_child(1, 2, Genome::default(), &mut rng()); // id 3

        nation.bury(2); // the father
        assert_eq!(nation.citizens[0].grief, GRIEF_PARTNER_OR_CHILD); // his partner
        assert_eq!(nation.citizens[1].grief, GRIEF_PARENT); // his child

        nation.bury(3); // then the child
        assert_eq!(nation.citizens[0].grief, 2.0 * GRIEF_PARTNER_OR_CHILD);
    }

    #[test]
    fn a_newborn_starts_at_the_level_of_their_mood() {
        let mut nation = nation_with_couple();
        let cheerful = Genome::default().with_trait(Trait::Mood, true);

        nation.add_child(1, 2, cheerful, &mut rng());

        assert_eq!(nation.citizens[2].happiness, 1.0);
    }

    #[test]
    fn each_evening_happiness_moves_towards_how_the_day_went() {
        let mut nation = nation_with_couple(); // jobless hard workers, in a couple
        for citizen in &mut nation.citizens {
            citizen.ate_today = true;
        }

        nation.update_happiness(); // fed (+1) but jobless (-1): a day worth 0
        assert_eq!(nation.citizens[0].happiness, 0.0);

        nation.citizens[0].employer = Some(0);
        nation.update_happiness(); // fed and working: a day worth 2
        assert!((nation.citizens[0].happiness - 2.0 / 30.0).abs() < 1e-12);
    }

    // ---------- Food and deaths ----------

    #[test]
    fn richest_of_the_family_pays_for_bread() {
        let mut nation = nation_with_couple();
        nation.add_child(1, 2, Genome::default(), &mut rng());
        nation.citizens[1].bank_account.balance = 300.0; // the father is richer
        let index_by_id = nation.index_by_id();

        assert_eq!(nation.payer_index(2, &index_by_id), 1); // child -> father
        assert_eq!(nation.payer_index(0, &index_by_id), 1); // wife -> husband
        assert_eq!(nation.payer_index(1, &index_by_id), 1); // pays for himself
    }

    #[test]
    fn a_citizen_dies_when_their_body_has_used_up_its_reserve() {
        let mut nation = nation_with_couple();
        nation.citizens[0].food_reserve = -20.0; // exhausted, still alive
        nation.citizens[1].food_reserve = -30.0; // a month of food missing

        let (deaths, starved, _) = nation.deaths(&mut rng());

        assert_eq!(deaths, 1);
        assert_eq!(starved, 1);
        assert_eq!(nation.citizens.len(), 1);
        assert_eq!(nation.citizens[0].id, 1);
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
        nation.add_child(1, 2, Genome::default(), &mut rng);
        nation.add_child(1, 2, Genome::default(), &mut rng);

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
        let mut nation = nation_with_couple();
        nation.add_citizen(30, Gender::Male); // single, no children

        nation.bury(3);

        assert_eq!(nation.treasury.balance, 100.0);
    }

    // ---------- The whole nation ----------

    /// Runs the default nation for some years and checks that money only appears when
    /// the central bank lends, and only disappears when it is paid back.
    fn check_money_only_moves_through_the_central_bank(legislation: &Legislation, years: Day) {
        let mut rng = rng();
        let mut nation = create_nation(60, &mut rng, GeneRng::default());
        nation.rates = Rates {
            central_bank: 0.02,
            bank: 0.05,
            founding: 0.05,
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
