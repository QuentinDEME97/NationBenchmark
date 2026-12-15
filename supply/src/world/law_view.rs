//! What the laws can see and do in the world: the `World` trait of the law engine,
//! implemented for the nation.
//!
//! To make something new governable, add it to the legal vocabulary
//! (`law/schema.rs`) and give its value here.

use super::economy::{BankAccount, item, item_named};
use super::nation::Nation;
use super::people::Citizen;
use crate::calendar::{Day, is_winter, year_of};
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
fn citizen_field(citizen: &Citizen, name: &str, today: Day) -> f64 {
    match name {
        "age" => citizen.age(today) as f64,
        "adult" => truth(citizen.is_adult(today)),
        "savings" => citizen.bank_account.balance,
        "wage" => citizen.wage_today,
        "employed" => truth(citizen.employer.is_some()),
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
            EntityKind::Company => (0..self.companies.len()).map(EntityRef::Company).collect(),
            EntityKind::State => vec![EntityRef::State],
        }
    }

    fn related(&self, from: EntityRef, relation: Relation) -> Vec<EntityRef> {
        let today = self.day;
        match (relation, from) {
            (Relation::Employees, EntityRef::Company(company)) => {
                self.citizens_where(|c| c.employer == Some(company))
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
            (Relation::Companies, _) => (0..self.companies.len()).map(EntityRef::Company).collect(),
            (Relation::State, _) => vec![EntityRef::State],
            // Law files are checked when loaded, so no other pair is ever asked
            _ => vec![],
        }
    }

    fn field(&self, of: EntityRef, name: &str) -> f64 {
        match of {
            EntityRef::Citizen(id) => match self.citizen(id) {
                Some(citizen) => citizen_field(citizen, name, self.day),
                None => 0.0,
            },
            EntityRef::Company(index) => {
                let company = &self.companies[index];
                match name {
                    "money" => company.bank_account.balance,
                    "spare_money" => company.spare_money(),
                    "price" => company.price,
                    "wage" => company.wage,
                    "debt" => company.debt,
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
            "workers" => self.workers() as f64,
            "wage" => self.average_wage(),
            "money" => self.total_money(),
            "savings" => self.citizens.iter().map(|c| c.bank_account.balance).sum(),
            "loans" => self.loans(),
            "year" => year_of(today) as f64,
            "winter" => truth(is_winter(today)),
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
    use crate::world::people::Gender;

    /// Day 0: a couple aged 30 (ids 1 and 2), their child aged 2 (id 3),
    /// a single adult aged 20 (id 4) who works for company 0.
    fn family() -> Nation {
        let mut rng = StdRng::seed_from_u64(1);
        let mut nation = Nation::new(1, "Test");
        nation.add_citizen(30, Gender::Female, &mut rng);
        nation.add_citizen(30, Gender::Male, &mut rng);
        nation.citizens[0].partner_id = Some(2);
        nation.citizens[1].partner_id = Some(1);
        nation.day = -2 * crate::calendar::DAYS_PER_YEAR;
        nation.add_child(1, 2, &mut rng);
        nation.day = 0;
        nation.add_citizen(20, Gender::Male, &mut rng);
        nation.citizens[3].employer = Some(0);
        nation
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
}
