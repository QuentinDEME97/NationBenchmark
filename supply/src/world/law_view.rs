//! What the laws can see and do in the world: the `World` trait of the law engine,
//! implemented for the nation.
//!
//! To make something new governable, add it to the legal vocabulary
//! (`law/schema.rs`) and give its value here.

use super::economy::{BankAccount, item, item_named};
use super::nation::Nation;
use super::people::Citizen;
use crate::calendar::{DAYS_PER_YEAR, Day, is_winter, year_of};
use crate::law::{EntityKind, EntityRef, Relation, World};

impl Nation {
    /// The citizen with this id, if alive.
    /// The list is always sorted by id (new citizens get bigger ids and are added at
    /// the end; removing the dead keeps the order), so a binary search finds them fast.
    fn citizen(&self, id: u32) -> Option<&Citizen> {
        let index = self
            .citizens
            .binary_search_by_key(&id, |citizen| citizen.id)
            .ok()?;
        Some(&self.citizens[index])
    }

    /// The bank account behind an entity.
    fn account(&self, of: EntityRef) -> Option<&BankAccount> {
        match of {
            EntityRef::Citizen(id) => self.citizen(id).map(|citizen| &citizen.bank_account),
            EntityRef::Company(index) => self
                .companies
                .get(index)
                .map(|company| &company.bank_account),
            EntityRef::State => Some(&self.treasury),
        }
    }

    fn account_mut(&mut self, of: EntityRef) -> Option<&mut BankAccount> {
        match of {
            EntityRef::Citizen(id) => {
                let index = self
                    .citizens
                    .binary_search_by_key(&id, |citizen| citizen.id)
                    .ok()?;
                Some(&mut self.citizens[index].bank_account)
            }
            EntityRef::Company(index) => self
                .companies
                .get_mut(index)
                .map(|company| &mut company.bank_account),
            EntityRef::State => Some(&mut self.treasury),
        }
    }

    /// The companies still open: a closed company is out of the laws' reach.
    fn open_company_refs(&self) -> Vec<EntityRef> {
        (0..self.companies.len())
            .filter(|&c| !self.companies[c].closed)
            .map(EntityRef::Company)
            .collect()
    }

    /// The citizens for which `keep` is true, as entities.
    fn citizens_where(&self, keep: impl Fn(&Citizen) -> bool) -> Vec<EntityRef> {
        self.citizens
            .iter()
            .filter(|citizen| keep(citizen))
            .map(|citizen| EntityRef::Citizen(citizen.id))
            .collect()
    }
}

/// A condition as a number: 1 for true, 0 for false.
fn truth(condition: bool) -> f64 {
    if condition { 1.0 } else { 0.0 }
}

/// The fields of a citizen, as named in the law files.
fn citizen_field(nation: &Nation, citizen: &Citizen, name: &str) -> f64 {
    let today = nation.day;
    match name {
        "age" => citizen.age(today) as f64,
        "adult" => truth(citizen.is_adult(today)),
        "savings" => citizen.bank_account.balance,
        "wage" => citizen.wage_today,
        "employed" => truth(citizen.employer.is_some()),
        "seeking" => truth(citizen.is_seeking_work(today, nation.bread_price())),
        "days_employed" if citizen.employer.is_some() => (today - citizen.hired_day) as f64,
        "hungry" => truth(citizen.is_hungry()),
        "cold" => truth(citizen.cold),
        _ => 0.0,
    }
}

impl World for Nation {
    fn day(&self) -> Day {
        self.day
    }

    fn all(&self, kind: EntityKind) -> Vec<EntityRef> {
        match kind {
            EntityKind::Citizen => self.citizens_where(|_| true),
            EntityKind::Company => self.open_company_refs(),
            EntityKind::State => vec![EntityRef::State],
        }
    }

    fn related(&self, from: EntityRef, relation: Relation) -> Vec<EntityRef> {
        let today = self.day;
        match (relation, from) {
            // The owner who works in their company is not one of its employees
            (Relation::Employees, EntityRef::Company(company)) => {
                let owner = self.companies.get(company).and_then(|c| c.owner);
                self.citizens_where(|c| c.employer == Some(company) && Some(c.id) != owner)
            }
            (Relation::Owner, EntityRef::Company(company)) => {
                let owner = self.companies.get(company).and_then(|c| c.owner);
                self.citizens_where(|c| Some(c.id) == owner)
            }
            (Relation::Bank, _) => match self.bank() {
                Some(bank) => vec![EntityRef::Company(bank)],
                None => vec![],
            },
            (Relation::Public, EntityRef::Company(company)) => {
                match self.public_company_of(company) {
                    Some(public) => vec![EntityRef::Company(public)],
                    None => vec![],
                }
            }
            (Relation::Employer, EntityRef::Citizen(id)) => {
                match self.citizen(id).and_then(|c| c.employer) {
                    Some(company) => vec![EntityRef::Company(company)],
                    None => vec![],
                }
            }
            // Children: those who are not adults yet
            (Relation::Children, EntityRef::Citizen(id)) => self.citizens_where(|c| {
                (c.mother_id == Some(id) || c.father_id == Some(id)) && !c.is_adult(today)
            }),
            (Relation::Parents, EntityRef::Citizen(id)) => match self.citizen(id) {
                Some(child) => self.citizens_where(|c| {
                    child.mother_id == Some(c.id) || child.father_id == Some(c.id)
                }),
                None => vec![],
            },
            (Relation::Partner, EntityRef::Citizen(id)) => {
                self.citizens_where(|c| c.partner_id == Some(id))
            }
            (Relation::Citizens, _) => self.citizens_where(|_| true),
            (Relation::Adults, _) => self.citizens_where(|c| c.is_adult(today)),
            (Relation::Companies, _) => self.open_company_refs(),
            (Relation::State, _) => vec![EntityRef::State],
            // Law files are checked when loaded, so no other pair is ever asked
            _ => vec![],
        }
    }

    fn field(&self, of: EntityRef, name: &str) -> f64 {
        match of {
            EntityRef::Citizen(id) => match self.citizen(id) {
                Some(citizen) => citizen_field(self, citizen, name),
                None => 0.0,
            },
            EntityRef::Company(index) => {
                let company = &self.companies[index];
                match name {
                    "money" => company.bank_account.balance,
                    "spare_money" => company.spare_money(),
                    "price" => company.price,
                    // What a unit costs to make at today's prices: inputs and wages
                    "cost" => company.unit_cost,
                    "wage" => company.wage, // offered to newcomers
                    "debt" => company.debt,
                    "workers" => self.workers_of(index) as f64,
                    "private" => truth(company.is_private()),
                    "ownerless" => truth(company.ownerless_since.is_some()),
                    "age" => (self.day - company.founded).div_euclid(DAYS_PER_YEAR) as f64,
                    "profit" => company.profit,
                    "wages" => company.wage_bill,
                    "credit" => self.credit_room(index),
                    // The other open companies that make what it makes
                    "rivals" => self
                        .producers_of(company.output())
                        .iter()
                        .filter(|&&other| other != index)
                        .count() as f64,
                    _ => 0.0,
                }
            }
            EntityRef::State => match name {
                "treasury" => self.treasury.balance,
                "debt" => self.state_debt,
                _ => 0.0,
            },
        }
    }

    /// The lowest price asked for the item (0 if nobody makes it).
    fn price(&self, item: &str) -> f64 {
        item_named(item)
            .and_then(|item| self.prices().get(&item.id).copied())
            .unwrap_or(0.0)
    }

    fn makes(&self, of: EntityRef) -> Option<String> {
        match of {
            EntityRef::Company(index) => {
                let output = self.companies.get(index)?.output();
                Some(item(output).name.to_string())
            }
            _ => None,
        }
    }

    fn nation(&self, name: &str) -> f64 {
        let today = self.day;
        let count = |keep: &dyn Fn(&Citizen) -> bool| {
            self.citizens.iter().filter(|c| keep(c)).count() as f64
        };
        match name {
            "population" => self.citizens.len() as f64,
            "adults" => count(&|c| c.is_adult(today)),
            "children" => count(&|c| !c.is_adult(today)),
            "unemployed" => count(&|c| c.is_adult(today) && c.employer.is_none()),
            "seekers" => {
                let bread_price = self.bread_price();
                count(&|c| c.is_seeking_work(today, bread_price))
            }
            "workers" => self.workers() as f64,
            "wage" => self.average_wage(),
            "money" => self.total_money(),
            "savings" => self.citizens.iter().map(|c| c.bank_account.balance).sum(),
            "loans" => self.loans(),
            "happiness" => self.adults_happiness(|_| true),
            "companies" => self.open_companies() as f64,
            "private_companies" => self
                .companies
                .iter()
                .filter(|company| !company.closed && company.is_private())
                .count() as f64,
            "year" => year_of(today) as f64,
            "winter" => truth(is_winter(today)),
            "bank_rate" => self.rates.bank,
            "founding_rate" => self.rates.founding,
            // The statistics of the last year closed, and today's unemployment
            "gdp_per_capita" | "inflation" | "unemployment_rate" | "budget_balance"
            | "public_debt_ratio" => self.statistic(name),
            _ => 0.0,
        }
    }

    fn balance(&self, of: EntityRef) -> f64 {
        self.account(of)
            .map(|account| account.balance)
            .unwrap_or(0.0)
    }

    fn transfer(&mut self, from: EntityRef, to: EntityRef, amount: f64) -> f64 {
        let paid = amount.min(self.balance(from)).max(0.0);
        if paid == 0.0 || self.account(to).is_none() {
            return 0.0;
        }
        if let Some(account) = self.account_mut(from) {
            account.balance -= paid;
        }
        if let Some(account) = self.account_mut(to) {
            account.balance += paid;
        }
        // What a citizen receives counts in what their household has coming in
        if let EntityRef::Citizen(id) = to {
            if let Ok(index) = self.citizens.binary_search_by_key(&id, |c| c.id) {
                self.citizens[index].receive_other_income(paid);
            }
        }
        self.count_transfer(from, to, paid);
        paid
    }

    /// Only the State borrows to pay the laws: from the central bank, with no limit.
    fn borrow(&mut self, who: EntityRef, amount: f64) -> f64 {
        if who != EntityRef::State || amount <= 0.0 {
            return 0.0;
        }
        self.state_borrows(amount);
        amount
    }
}

#[cfg(test)]
mod tests {
    use rand::{SeedableRng, rngs::StdRng};

    use super::*;
    use crate::world::genome::{Genome, Trait};
    use crate::world::people::Gender;

    /// Day 0: a couple aged 30 (ids 1 and 2), their child aged 2 (id 3),
    /// a single adult aged 20 (id 4) who works for company 0.
    fn family() -> Nation {
        let mut rng = StdRng::seed_from_u64(1);
        let mut nation = Nation::new(1, "Test");
        nation.add_citizen(30, Gender::Female);
        nation.add_citizen(30, Gender::Male);
        nation.citizens[0].partner_id = Some(2);
        nation.citizens[1].partner_id = Some(1);
        nation.day = -2 * crate::calendar::DAYS_PER_YEAR;
        nation.add_child(1, 2, Genome::default(), &mut rng);
        nation.day = 0;
        nation.add_citizen(20, Gender::Male);
        nation.citizens[3].employer = Some(0);
        nation
    }

    #[test]
    fn laws_see_who_owns_a_private_company_and_spare_it_the_dividend() {
        use crate::law::Legislation;
        use crate::world::economy::{Company, Factory, Recipe, WATER};

        let mut nation = family();
        let well = |name: &str| {
            let recipe = Recipe {
                outputs: vec![(WATER, 1.0)],
                labor: 1.0,
                days: 1,
                ..Default::default()
            };
            let factory = Factory {
                name: name.to_string(),
                recipes: vec![recipe],
            };
            Company::new(factory, 1.0, 1.0)
        };
        nation.companies.push(well("well"));
        nation.companies.push(well("well 2"));
        nation.companies[1].owner = Some(4); // the single adult works in their own company
        nation.citizens[3].employer = Some(1);

        assert_eq!(nation.field(EntityRef::Company(0), "private"), 0.0);
        assert_eq!(nation.field(EntityRef::Company(1), "private"), 1.0);
        assert_eq!(
            ids(nation.related(EntityRef::Company(1), Relation::Owner)),
            [4]
        );
        assert!(
            nation
                .related(EntityRef::Company(0), Relation::Owner)
                .is_empty()
        );
        // The owner works there, but is not one of its employees
        assert!(
            nation
                .related(EntityRef::Company(1), Relation::Employees)
                .is_empty()
        );

        let dividend = Legislation::parse(
            "- law: dividende\n  rules:\n    - entity: Company\n      pays: self.money * 0.1\n      to: State\n      if: not self.private",
        )
        .unwrap();
        dividend.apply_payments(&mut nation);
        assert_eq!(nation.companies[0].bank_account.balance, 450.0);
        assert_eq!(nation.companies[1].bank_account.balance, 500.0);
    }

    fn ids(entities: Vec<EntityRef>) -> Vec<u32> {
        entities
            .into_iter()
            .map(|entity| match entity {
                EntityRef::Citizen(id) => id,
                _ => panic!("not a citizen"),
            })
            .collect()
    }

    #[test]
    fn relations_follow_the_family_and_the_jobs() {
        let nation = family();

        assert_eq!(
            ids(nation.related(EntityRef::Citizen(1), Relation::Children)),
            vec![3]
        );
        assert_eq!(
            ids(nation.related(EntityRef::Citizen(3), Relation::Parents)),
            vec![1, 2]
        );
        assert_eq!(
            ids(nation.related(EntityRef::Citizen(1), Relation::Partner)),
            vec![2]
        );
        assert_eq!(
            ids(nation.related(EntityRef::Company(0), Relation::Employees)),
            vec![4]
        );
        assert_eq!(
            nation.related(EntityRef::Citizen(4), Relation::Employer),
            vec![EntityRef::Company(0)]
        );
        assert_eq!(
            ids(nation.related(EntityRef::State, Relation::Adults)),
            vec![1, 2, 4]
        );
    }

    #[test]
    fn fields_and_nation_numbers() {
        let mut nation = family();
        nation.citizens[3].wage_today = 1.5;

        assert_eq!(nation.field(EntityRef::Citizen(3), "age"), 2.0);
        assert_eq!(nation.field(EntityRef::Citizen(3), "adult"), 0.0);
        assert_eq!(nation.field(EntityRef::Citizen(4), "employed"), 1.0);
        assert_eq!(nation.field(EntityRef::Citizen(1), "savings"), 100.0);
        assert_eq!(nation.nation("population"), 4.0);
        assert_eq!(nation.nation("children"), 1.0);
        assert_eq!(nation.nation("unemployed"), 2.0);
        assert_eq!(nation.nation("workers"), 1.0);
        assert_eq!(nation.nation("wage"), 1.5); // the average over those who work
        let savings: f64 = nation.citizens.iter().map(|c| c.bank_account.balance).sum();
        assert_eq!(nation.nation("savings"), savings);
        assert_eq!(nation.nation("money"), savings); // no company, an empty treasury
        assert_eq!(nation.nation("loans"), 0.0);
        assert_eq!(nation.nation("year"), 1.0);
        assert_eq!(nation.nation("winter"), 1.0); // the 1st of January
        assert_eq!(nation.field(EntityRef::Citizen(1), "cold"), 0.0);
    }

    #[test]
    fn a_job_seeker_is_an_adult_without_a_job_who_looks_for_one() {
        let mut nation = family(); // no bakery: bread costs nothing
        nation.citizens[0].genome = Genome::default().with_trait(Trait::Work, false); // lazy
        nation.citizens[1].genome = Genome::default();

        assert_eq!(nation.field(EntityRef::Citizen(1), "seeking"), 0.0); // lazy, 100 put aside
        assert_eq!(nation.field(EntityRef::Citizen(2), "seeking"), 1.0);
        assert_eq!(nation.field(EntityRef::Citizen(3), "seeking"), 0.0); // a child
        assert_eq!(nation.field(EntityRef::Citizen(4), "seeking"), 0.0); // has a job
        assert_eq!(nation.nation("seekers"), 1.0);
        assert_eq!(nation.nation("unemployed"), 2.0); // the lazy woman too

        nation.citizens[0].food_reserve = 1.0; // hungry: in need, she looks for work
        assert_eq!(nation.nation("seekers"), 2.0);
    }

    #[test]
    fn the_happiness_of_the_nation_is_a_poll_of_its_adults() {
        let mut nation = family();
        for (citizen, happiness) in nation.citizens.iter_mut().zip([1.0, 2.0, -5.0, 3.0]) {
            citizen.happiness = happiness;
        }

        assert_eq!(nation.nation("happiness"), 2.0); // the child is not asked
    }

    #[test]
    fn transfer_never_moves_more_than_the_payer_has() {
        let mut nation = family();

        assert_eq!(
            nation.transfer(EntityRef::Citizen(1), EntityRef::State, 30.0),
            30.0
        );
        assert_eq!(
            nation.transfer(EntityRef::Citizen(1), EntityRef::State, 500.0),
            70.0
        );
        assert_eq!(nation.treasury.balance, 100.0);
        assert_eq!(nation.balance(EntityRef::Citizen(1)), 0.0);
    }

    #[test]
    fn a_law_payment_received_counts_in_what_comes_in_and_a_tax_paid_takes_nothing_off() {
        let mut nation = family();
        nation.treasury.balance = 100.0;

        nation.transfer(EntityRef::State, EntityRef::Citizen(1), 30.0);
        nation.transfer(EntityRef::Citizen(1), EntityRef::State, 15.0);

        // A month's average: 30 received today is 1.0 a day
        assert!((nation.citizens[0].other_income - 1.0).abs() < 1e-12);
    }

    #[test]
    fn laws_see_how_old_a_company_is_what_it_earned_this_year_and_what_it_could_borrow() {
        use crate::world::economy::{BankAccount, Company, Factory, LOANS, Recipe, WATER};

        let mut nation = family();
        let company = |name: &str, item| {
            let recipe = Recipe {
                outputs: vec![(item, 100.0)],
                labor: 1.0,
                days: 1,
                ..Default::default()
            };
            let factory = Factory {
                name: name.to_string(),
                recipes: vec![recipe],
            };
            Company::new(factory, 0.5, 100.0)
        };
        let mut well = company("well", WATER);
        well.founded = 100;
        nation.companies.push(well);
        let well = EntityRef::Company(0);

        // Founded on day 100: a year old on day 465
        nation.day = 464;
        assert_eq!(nation.field(well, "age"), 0.0);
        nation.day = 465;
        assert_eq!(nation.field(well, "age"), 1.0);

        // It sells 10 L at 0.5 that cost 0.2 each to make: it earned 3 this year, until
        // the first of January
        let seller = &mut nation.companies[0];
        seller.inventory.add(WATER, 100.0);
        seller.stock_cost = 20.0;
        seller.sell(10.0, &mut BankAccount { balance: 100.0 }, f64::INFINITY);
        assert!((nation.field(well, "profit") - 3.0).abs() < 1e-9);
        nation.companies[0].start_day(2 * DAYS_PER_YEAR);
        assert_eq!(nation.field(well, "profit"), 0.0);

        // Without a bank it can borrow nothing; with one, as long as its instalments stay
        // under 35 % of its sales of 50 a day
        nation.companies[0].wage_bill = 2.0;
        assert_eq!(nation.field(well, "wages"), 2.0);
        assert_eq!(nation.field(well, "credit"), 0.0);
        nation.companies.push(company("bank", LOANS));
        assert!((nation.field(well, "credit") - 0.35 * 50.0 * 365.0).abs() < 1e-6);

        // The laws can name the bank, and count the other companies that make water
        assert_eq!(
            nation.related(EntityRef::State, Relation::Bank),
            [EntityRef::Company(1)]
        );
        assert_eq!(nation.field(well, "rivals"), 0.0);
        nation.companies.push(company("well 2", WATER));
        assert_eq!(nation.field(well, "rivals"), 1.0);
    }
}
