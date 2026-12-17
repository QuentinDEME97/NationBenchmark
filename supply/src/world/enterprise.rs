//! Companies founded by citizens. An entrepreneur spots an opportunity, puts in their
//! savings and a loan from the bank, and works there without a wage. A new farm borrows
//! enough to last until its first harvest, and pays nothing back before it. Every
//! evening the owner takes a tenth of the spare money. A private company that fails
//! closes for good, and it passes to an heir when its owner dies. All of this is
//! behaviour, not law.

use std::collections::HashSet;

use rand::{Rng, rngs::StdRng};

use super::economy::{Company, Factory};
use super::genome::Trait;
use super::nation::Nation;
use super::people::{Citizen, SAVINGS_CUSHION_BREADS};

/// An entrepreneur looks for an opportunity about once a year.
pub const LOOKS_PER_DAY: f64 = 1.0 / 365.0;
/// A new company starts with 100 breads of capital, a new farm with a year of its costs:
/// the founder's savings above their cushion, and a loan from the bank for the rest.
pub const CAPITAL_BREADS: f64 = 100.0;
/// A newcomer sells 5 % cheaper than the cheapest company of its trade, to win customers.
pub const UNDERCUT: f64 = 0.95;
/// Every evening, the owner takes this share of the company's spare money.
pub const OWNER_SHARE: f64 = 0.1;

/// What an entrepreneur looks at to choose a trade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    /// The trade whose companies earn the most each day
    Gain,
    /// The trade that sells furthest above its cost
    Margin,
    /// The trade whose customers left empty-handed today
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

/// One trade as an entrepreneur sees it: its open companies and what they do today.
pub struct Trade {
    pub companies: Vec<usize>,
    /// What they earn each day, all together: (price - unit cost) × sales
    pub gain: f64,
    /// How far they sell above their cost: price / unit cost - 1
    pub margin: f64,
    /// What the customers turned away today would have paid
    pub shortage: f64,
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
    /// Every trade of the open companies, the bank aside, in the order of their items.
    pub fn trades(&self) -> Vec<Trade> {
        let mut items: Vec<u32> = self
            .companies
            .iter()
            .filter(|company| !company.closed && !company.is_bank())
            .map(|company| company.output())
            .collect();
        items.sort();
        items.dedup();

        items
            .into_iter()
            .map(|item| {
                let companies = self.producers_of(item);
                let (mut gain, mut price, mut cost, mut shortage) = (0.0, 0.0, 0.0, 0.0);
                for &c in &companies {
                    let company = &self.companies[c];
                    gain += (company.price - company.unit_cost) * company.demand_ema;
                    price += company.price;
                    cost += company.unit_cost;
                    shortage += (company.last_demand - company.last_sold).max(0.0) * company.price;
                }
                let margin = if cost > 0.0 { price / cost - 1.0 } else { 0.0 };
                Trade {
                    gain,
                    margin,
                    shortage,
                    companies,
                }
            })
            .collect()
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
    /// opportunity about once a year, following a signal drawn from their Daring.
    pub fn found_companies(&mut self, rng: &mut StdRng) {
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

        for founder in founders {
            let daring = self.citizens[founder].genome.trait_value(Trait::Daring);
            if let Some(trade) = self.spot(Signal::choose(daring, rng)) {
                self.found_company(founder, &trade);
            }
        }
    }

    /// The founder copies the recipe of the cheapest company of the trade and sells 5 %
    /// cheaper. They put in their savings above their cushion, up to the capital, and the
    /// bank lends the rest. They leave their job to work there without a wage.
    pub fn found_company(&mut self, founder: usize, trade: &Trade) -> usize {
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
        company.owner = Some(self.citizens[founder].id);
        company.revenue_ema = 0.0; // no sales yet: the bank lends on its founding loan only

        // An input that the recipe makes again and that nobody sells, like the baker's
        // sourdough, is started at home: enough for the first days of work
        let recipe = company.recipe().clone();
        let batches = (share_of_demand / recipe.net_output()).ceil().max(1.0);
        for &(input, qty) in &recipe.inputs {
            let made_here = recipe.outputs.iter().any(|&(output, _)| output == input);
            if made_here && self.producers_of(input).is_empty() {
                company.inventory.add(input, qty * batches);
            }
        }

        // A farm pays nothing back before its first harvest
        let first_due = if recipe.season.is_some() {
            self.day + company.days_until_harvest(self.day)
        } else {
            self.day + 1
        };

        // The capital: no money appears, it comes from the founder and from a loan
        let capital = self.founding_capital(&company);
        let spare = self.citizens[founder].bank_account.balance
            - SAVINGS_CUSHION_BREADS * self.bread_price();
        let own = spare.clamp(0.0, capital);
        self.citizens[founder].bank_account.balance -= own;
        company.bank_account.balance = own;
        self.companies.push(company);
        let index = self.companies.len() - 1;
        self.lend_to_found(index, capital - own, first_due);

        let citizen = &mut self.citizens[founder];
        citizen.employer = Some(index);
        citizen.hired_day = self.day;
        index
    }

    /// The capital of a new company: 100 breads. A farm must also last until its first
    /// harvest: its capital is a year of its costs, seed included, if that is more.
    fn founding_capital(&self, company: &Company) -> f64 {
        let capital = CAPITAL_BREADS * self.bread_price();
        let recipe = company.recipe();
        if recipe.season.is_none() {
            return capital;
        }
        let prices = self.prices();
        let inputs: f64 = recipe
            .inputs
            .iter()
            .map(|(item, qty)| qty * prices.get(item).copied().unwrap_or(0.0))
            .sum();
        let batch = recipe.labor * company.wage + inputs;
        capital.max(company.land as f64 * batch)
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
    /// money. It runs after the repayments: debts come first.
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
            let share = company.spare_money() * OWNER_SHARE;
            company.bank_account.balance -= share;
            self.citizens[index].bank_account.balance += share;
        }
    }

    /// A private company closes for good. Its workers leave; its money pays back what it
    /// can of its debt, and the rest of the debt is wiped out, as in a bankruptcy. What is
    /// left goes to its owner, or to the State if the owner is dead. Its stock is lost.
    pub fn close_company(&mut self, c: usize) {
        for citizen in &mut self.citizens {
            if citizen.employer == Some(c) {
                citizen.employer = None;
            }
        }
        let company = &mut self.companies[c];
        let repaid = company.debt.min(company.bank_account.balance);
        let wiped = company.debt - repaid;
        company.bank_account.balance -= repaid;
        company.debt = 0.0;
        company.loans.clear();
        company.defaulted = false;
        let left = std::mem::take(&mut company.bank_account.balance);
        company.closed = true;
        company.planned_output = 0.0;
        company.batches_in_progress.clear();
        company.inventory.stock.clear();
        company.stock_cost = 0.0;
        company.work_cost = 0.0;
        let owner = company.owner;

        // The bank passes on to the central bank what it gets back, and loses the rest
        self.write_off(repaid, wiped);
        match owner.and_then(|id| self.citizens.iter_mut().find(|c| c.id == id)) {
            Some(citizen) => citizen.bank_account.balance += left,
            None => self.treasury.balance += left,
        }
    }

    /// When an owner dies, their companies pass to their partner, or else to their
    /// eldest child; the heir does not have to work there. Without heir, they close.
    /// An heir may own several companies: one they founded, others they inherited.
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
            match heir {
                Some(heir) => self.companies[c].owner = Some(heir),
                None => self.close_company(c),
            }
        }
    }

    /// Companies that are still open, the bank included.
    pub fn open_companies(&self) -> usize {
        self.companies.iter().filter(|c| !c.closed).count()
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
    use crate::world::economy::{BREAD, FLOUR, LOANS, Recipe, SALT, WATER, WHEAT, YEAST};
    use crate::world::finance::{FOUNDING_LOAN_DAYS, MAX_LOAN_DAYS};
    use crate::world::genome::Genome;
    use crate::world::people::Gender;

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
        nation.found_company(0, &trade)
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
    fn a_new_farm_borrows_a_year_of_costs_and_pays_back_after_its_first_harvest() {
        let mut nation = nation_with_entrepreneur(200.0);
        nation.companies.push(farm()); // company 2
        let trade = nation
            .trades()
            .into_iter()
            .find(|t| t.companies == [2])
            .unwrap();
        let new = nation.found_company(0, &trade);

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

    #[test]
    fn without_heir_a_company_closes_and_the_state_gets_its_money() {
        let mut nation = nation_with_entrepreneur(200.0);
        let new = found_a_bakery(&mut nation);

        let founder = nation.citizens.remove(0);
        nation.pass_on_companies(&founder);

        assert!(nation.companies[new].closed);
        assert!((nation.treasury.balance - 100.0).abs() < 1e-9);
    }
}
