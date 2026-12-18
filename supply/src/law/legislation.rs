//! Laws once read and checked, and how the engine applies them to a world.

use super::expr::{Expr, Scope, Variable};
use super::schema::{Action, EntityKind, Relation};
use super::{EntityRef, World};
use crate::calendar::{Every, year_of};

/// All the laws of the nation, in the order of the law file.
#[derive(Default)]
pub struct Legislation {
    pub laws: Vec<Law>,
    /// For each law, the rules of other laws that exempt from it: (law, rule)
    exemptions: Vec<Vec<(usize, usize)>>,
}

pub struct Law {
    pub name: String,
    /// Free text for people; the engine does not read it
    pub description: Option<String>,
    /// First year the law is in force (years start at 1)
    pub from_year: i64,
    /// Year the law is repealed: it is no longer in force that year. None = never
    pub until_year: Option<i64>,
    pub rules: Vec<Rule>,
}

pub struct Rule {
    /// The kind of entity the rule is about (`entity:`)
    pub entity: EntityKind,
    /// `makes:`: only the companies that make one of these items (empty: all of the kind)
    pub makes: Vec<String>,
    pub verb: Verb,
    /// Who receives the payment (`to:`) or the action (`who:`)
    pub targets: Relation,
    /// `if:`: the rule only applies when this is true
    pub condition: Option<Expr>,
    /// `every:`: how often a payment is made
    pub every: Every,
}

pub enum Verb {
    /// `pays: <amount>`: a payment the engine makes itself
    Pays(Expr),
    /// `pays_at_least: <amount>`: a floor on a payment the world makes (wages)
    PaysAtLeast(Expr),
    /// `cannot: <action>`: an action the world must not do
    Cannot(Action),
    /// `adds_to_price: <amount>`: a tax the buyer pays on top of the price, at each
    /// sale to a citizen (a VAT)
    AddsToPrice(Expr),
    /// `merges_into: public`: a company that waited in vain for a buyer merges into
    /// the company the relation leads to, instead of closing. The world asks when.
    MergesInto,
    /// `becomes: public`: a company that waited in vain for a buyer stays open, owned by
    /// the State, instead of closing, when no `merges_into` applies. Such a rule speaks
    /// of `self` only: its `targets` are unused.
    BecomesPublic,
    /// `exempt_from: <law>`: the entities the rule is about pay that law less, by
    /// `share` (1 without it: they are out of it). Such a rule speaks of `self` only: its
    /// `targets` are unused.
    ExemptFrom { law: String, share: Option<Expr> },
    /// `sells_at_most: <price>`: a company may not ask more for its goods. The world asks
    /// it once the company has set tomorrow's price. Such a rule speaks of `self` only: its
    /// `targets` are unused.
    SellsAtMost(Expr),
}

impl Law {
    pub fn in_force(&self, year: i64) -> bool {
        year >= self.from_year && self.until_year.is_none_or(|until| year < until)
    }

    /// True if the law moves money (`pays`, `adds_to_price`); false if it only sets limits.
    pub fn moves_money(&self) -> bool {
        self.rules
            .iter()
            .any(|rule| matches!(rule.verb, Verb::Pays(_) | Verb::AddsToPrice(_)))
    }

    /// One line for the list of laws printed at the start.
    pub fn summary(&self) -> String {
        match self.until_year {
            None if self.from_year <= 1 => self.name.clone(),
            None => format!("{} (from year {})", self.name, self.from_year),
            Some(until) => format!("{} (years {} to {})", self.name, self.from_year, until - 1),
        }
    }
}

impl Rule {
    /// The value of a variable when `me` applies the rule to `target`.
    fn value(world: &dyn World, variable: &Variable, me: EntityRef, target: EntityRef) -> f64 {
        match variable.scope {
            Scope::Me => entity_value(world, me, &variable.name),
            Scope::Target => entity_value(world, target, &variable.name),
            Scope::Price => world.price(&variable.name),
            Scope::Nation => world.nation(&variable.name),
        }
    }

    /// Is the `if:` true between `me` and `target`? (true when there is none)
    fn applies(&self, world: &dyn World, me: EntityRef, target: EntityRef) -> bool {
        match &self.condition {
            None => true,
            Some(condition) => {
                condition.eval(&|variable| Rule::value(world, variable, me, target)) != 0.0
            }
        }
    }

    /// Computes an amount for `me` and `target`. A negative amount counts as 0.
    fn amount(formula: &Expr, world: &dyn World, me: EntityRef, target: EntityRef) -> f64 {
        formula
            .eval(&|variable| Rule::value(world, variable, me, target))
            .max(0.0)
    }

    /// Is `target` one of the rule's targets for `me`?
    fn concerns(&self, world: &dyn World, me: EntityRef, target: EntityRef) -> bool {
        self.selects(world, me) && world.related(me, self.targets).contains(&target)
    }

    /// Is `me` one of the entities the rule is about (`entity:` and `makes:`)?
    fn selects(&self, world: &dyn World, me: EntityRef) -> bool {
        let made = || {
            world
                .makes(me)
                .is_some_and(|item| self.makes.contains(&item))
        };
        self.entity == me.kind() && (self.makes.is_empty() || made())
    }
}

/// A field of an entity, or the number of related entities when the name
/// is a relation (`target.children`). Logs read entities the same way.
pub fn entity_value(world: &dyn World, of: EntityRef, name: &str) -> f64 {
    match Relation::from_name(name) {
        Some(relation) => world.related(of, relation).len() as f64,
        None => world.field(of, name),
    }
}

impl Legislation {
    /// No law at all.
    #[allow(dead_code)] // used by the tests
    pub fn none() -> Legislation {
        Legislation::default()
    }

    /// Reads and checks a law file.
    pub fn load(path: &str) -> Result<Legislation, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {path}: {error}"))?;
        Legislation::parse(&text).map_err(|error| format!("{path}: {error}"))
    }

    /// Reads and checks laws written in YAML.
    pub fn parse(text: &str) -> Result<Legislation, String> {
        let laws = super::reading::read_laws(text)?;
        let mut exemptions = vec![Vec::new(); laws.len()];
        for (index, law) in laws.iter().enumerate() {
            for (rule_index, rule) in law.rules.iter().enumerate() {
                if let Verb::ExemptFrom { law: name, .. } = &rule.verb {
                    // The reading checked that the law exists
                    if let Some(exempted) = laws.iter().position(|other| other.name == *name) {
                        exemptions[exempted].push((index, rule_index));
                    }
                }
            }
        }
        Ok(Legislation { laws, exemptions })
    }

    /// How much of law `law` the laws in force exempt `me` from: 1 for all of it, 0 for
    /// none. When several exempt from it, the biggest exemption counts.
    fn exemption(&self, world: &dyn World, me: EntityRef, law: usize) -> f64 {
        let year = year_of(world.day());
        let mut exempted: f64 = 0.0;
        for &(index, rule_index) in &self.exemptions[law] {
            if !self.laws[index].in_force(year) {
                continue;
            }
            let rule = &self.laws[index].rules[rule_index];
            if let Verb::ExemptFrom { share, .. } = &rule.verb {
                if rule.selects(world, me) && rule.applies(world, me, me) {
                    let share = match share {
                        Some(formula) => {
                            formula.eval(&|variable| Rule::value(world, variable, me, me))
                        }
                        None => 1.0,
                    };
                    exempted = exempted.max(share.clamp(0.0, 1.0));
                }
            }
        }
        exempted
    }

    /// Makes every `pays` payment due today, law after law, in the order of the file.
    /// Returns the money moved by each law.
    pub fn apply_payments(&self, world: &mut dyn World) -> Vec<f64> {
        let day = world.day();
        let mut moved = vec![0.0; self.laws.len()];
        for (index, law) in self.laws.iter().enumerate() {
            if !law.in_force(year_of(day)) {
                continue;
            }
            let kept = |world: &dyn World, payer| 1.0 - self.exemption(world, payer, index);
            for rule in &law.rules {
                if let Verb::Pays(formula) = &rule.verb {
                    if rule.every.is_due(day) {
                        moved[index] += pay(world, rule, formula, &kept);
                    }
                }
            }
        }
        moved
    }

    /// The smallest amount the law requires `payer` to pay `payee` (0 without law).
    /// The world asks it before paying wages.
    pub fn minimum_payment(&self, world: &dyn World, payer: EntityRef, payee: EntityRef) -> f64 {
        self.floor(world, payer, payee, true)
    }

    /// The same floor for someone `payer` would hire. The world asks it to set the
    /// wage a company offers before it has workers.
    pub fn minimum_payment_if_hired(
        &self,
        world: &dyn World,
        payer: EntityRef,
        candidate: EntityRef,
    ) -> f64 {
        self.floor(world, payer, candidate, false)
    }

    /// The highest `pays_at_least` floor between `payer` and `payee`. With
    /// `already_target`, `payee` must already be one of the targets (an employee).
    fn floor(
        &self,
        world: &dyn World,
        payer: EntityRef,
        payee: EntityRef,
        already_target: bool,
    ) -> f64 {
        let year = year_of(world.day());
        let mut minimum = 0.0;
        for (index, law) in self.laws.iter().enumerate() {
            if !law.in_force(year) {
                continue;
            }
            for rule in &law.rules {
                if let Verb::PaysAtLeast(formula) = &rule.verb {
                    let concerned = if already_target {
                        rule.concerns(world, payer, payee)
                    } else {
                        rule.selects(world, payer)
                    };
                    if concerned && rule.applies(world, payer, payee) {
                        let kept = 1.0 - self.exemption(world, payer, index);
                        let floor = Rule::amount(formula, world, payer, payee) * kept;
                        minimum = f64::max(minimum, floor);
                    }
                }
            }
        }
        minimum
    }

    /// The tax added to each unit `seller` sells to a citizen, law by law
    /// (0 for a law without `adds_to_price`). The world asks it before selling.
    pub fn sales_taxes(&self, world: &dyn World, seller: EntityRef) -> Vec<f64> {
        let year = year_of(world.day());
        let mut taxes = vec![0.0; self.laws.len()];
        for (index, law) in self.laws.iter().enumerate() {
            if !law.in_force(year) {
                continue;
            }
            for rule in &law.rules {
                if let Verb::AddsToPrice(formula) = &rule.verb {
                    let state = EntityRef::State;
                    if rule.concerns(world, seller, state) && rule.applies(world, seller, state) {
                        let kept = 1.0 - self.exemption(world, seller, index);
                        taxes[index] += Rule::amount(formula, world, seller, state) * kept;
                    }
                }
            }
        }
        taxes
    }

    /// What a company that waited in vain for a buyer merges into, if a law says so
    /// (`merges_into`); None: it closes. The world asks it at the end of the wait.
    pub fn merges(&self, world: &dyn World, company: EntityRef) -> Option<EntityRef> {
        let year = year_of(world.day());
        for (index, law) in self.laws.iter().enumerate() {
            if !law.in_force(year) || self.exemption(world, company, index) >= 1.0 {
                continue;
            }
            for rule in &law.rules {
                if !matches!(rule.verb, Verb::MergesInto) || !rule.selects(world, company) {
                    continue;
                }
                let into = world.related(company, rule.targets).first().copied();
                if let Some(into) = into {
                    if rule.applies(world, company, into) {
                        return Some(into);
                    }
                }
            }
        }
        None
    }

    /// Does a law keep this company, which waited in vain for a buyer, open as a public
    /// company (`becomes: public`)? The world asks it when no `merges_into` applies.
    /// The lowest price a law lets `company` ask for its goods (`sells_at_most`), if one
    /// does. Like a ban, a ceiling is lifted only by a whole exemption.
    pub fn price_ceiling(&self, world: &dyn World, company: EntityRef) -> Option<f64> {
        let year = year_of(world.day());
        let mut ceiling: Option<f64> = None;
        for (index, law) in self.laws.iter().enumerate() {
            if !law.in_force(year) || self.exemption(world, company, index) >= 1.0 {
                continue;
            }
            for rule in &law.rules {
                if let Verb::SellsAtMost(formula) = &rule.verb {
                    if rule.selects(world, company) && rule.applies(world, company, company) {
                        let limit = Rule::amount(formula, world, company, company);
                        ceiling = Some(ceiling.map_or(limit, |lowest| lowest.min(limit)));
                    }
                }
            }
        }
        ceiling
    }

    pub fn nationalizes(&self, world: &dyn World, company: EntityRef) -> bool {
        let year = year_of(world.day());
        self.laws.iter().enumerate().any(|(index, law)| {
            law.in_force(year)
                && self.exemption(world, company, index) < 1.0
                && law.rules.iter().any(|rule| {
                    matches!(rule.verb, Verb::BecomesPublic)
                        && rule.selects(world, company)
                        && rule.applies(world, company, company)
                })
        })
    }

    /// May `actor` do `action` to `target`? The world asks it before acting.
    pub fn allows(
        &self,
        world: &dyn World,
        actor: EntityRef,
        action: Action,
        target: EntityRef,
    ) -> bool {
        let year = year_of(world.day());
        for (index, law) in self.laws.iter().enumerate() {
            // A partial exemption does not lift a ban: only a whole one does
            if !law.in_force(year) || self.exemption(world, actor, index) >= 1.0 {
                continue;
            }
            for rule in &law.rules {
                if let Verb::Cannot(forbidden) = &rule.verb {
                    if *forbidden == action
                        && rule.concerns(world, actor, target)
                        && rule.applies(world, actor, target)
                    {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// Every entity of the rule's kind pays each of its targets, less what an exemption
/// spares it (`kept`: the share of the law it still pays).
/// What is owed is worked out before any money moves. A payer who lacks money
/// first borrows it, if the world lends to it (the State can); a payer who still
/// cannot pay everything gives each target the same share of what it owes.
/// Returns the money moved.
fn pay(
    world: &mut dyn World,
    rule: &Rule,
    formula: &Expr,
    kept: &dyn Fn(&dyn World, EntityRef) -> f64,
) -> f64 {
    let mut moved = 0.0;
    for payer in world.all(rule.entity) {
        if !rule.selects(world, payer) {
            continue; // `makes:` leaves this company out
        }
        let kept = kept(world, payer);
        if kept <= 0.0 {
            continue; // exempted
        }

        // 1. What is owed to each target
        let mut owed = Vec::new();
        for target in world.related(payer, rule.targets) {
            if target != payer && rule.applies(world, payer, target) {
                let amount = Rule::amount(formula, world, payer, target) * kept;
                if amount > 0.0 {
                    owed.push((target, amount));
                }
            }
        }

        // 2. The payment: borrowed if need be, shared out if the payer still cannot pay
        let total: f64 = owed.iter().map(|(_, amount)| amount).sum();
        if total > world.balance(payer) {
            let lacking = total - world.balance(payer);
            world.borrow(payer, lacking);
        }
        let balance = world.balance(payer);
        let share = if total > balance {
            balance / total
        } else {
            1.0
        };
        for (target, amount) in owed {
            moved += world.transfer(payer, target, amount * share);
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::Day;

    /// A tiny world made for the tests: citizens with an age and some money,
    /// one company employing some of them, and the State.
    /// It shows that the engine works with any world that implements `World`.
    struct TestWorld {
        day: Day,
        /// (id, age, money, works for the company)
        citizens: Vec<(u32, f64, f64, bool)>,
        company_money: f64,
        treasury: f64,
        /// If true, the State borrows what it lacks
        state_can_borrow: bool,
        state_debt: f64,
    }

    impl TestWorld {
        fn new() -> TestWorld {
            TestWorld {
                day: 0,
                citizens: vec![
                    (1, 30.0, 100.0, true),
                    (2, 10.0, 0.0, false),
                    (3, 50.0, 1000.0, true),
                ],
                company_money: 50.0,
                treasury: 0.0,
                state_can_borrow: false,
                state_debt: 0.0,
            }
        }

        fn money(&mut self, of: EntityRef) -> &mut f64 {
            match of {
                EntityRef::Citizen(id) => {
                    &mut self.citizens.iter_mut().find(|c| c.0 == id).unwrap().2
                }
                EntityRef::Company(_) => &mut self.company_money,
                EntityRef::State => &mut self.treasury,
            }
        }
    }

    impl World for TestWorld {
        fn day(&self) -> Day {
            self.day
        }

        fn all(&self, kind: EntityKind) -> Vec<EntityRef> {
            match kind {
                EntityKind::Citizen => self
                    .citizens
                    .iter()
                    .map(|c| EntityRef::Citizen(c.0))
                    .collect(),
                EntityKind::Company => vec![EntityRef::Company(0)],
                EntityKind::State => vec![EntityRef::State],
            }
        }

        fn related(&self, from: EntityRef, relation: Relation) -> Vec<EntityRef> {
            match (relation, from) {
                (Relation::Employees, EntityRef::Company(_)) => self
                    .citizens
                    .iter()
                    .filter(|c| c.3)
                    .map(|c| EntityRef::Citizen(c.0))
                    .collect(),
                (Relation::Citizens, _) => self.all(EntityKind::Citizen),
                (Relation::State, _) => vec![EntityRef::State],
                _ => vec![],
            }
        }

        fn field(&self, of: EntityRef, name: &str) -> f64 {
            match (of, name) {
                (EntityRef::Citizen(id), "age") => {
                    self.citizens.iter().find(|c| c.0 == id).unwrap().1
                }
                (EntityRef::Citizen(id), "savings") => {
                    self.citizens.iter().find(|c| c.0 == id).unwrap().2
                }
                (EntityRef::State, "treasury") => self.treasury,
                _ => 0.0,
            }
        }

        fn price(&self, item: &str) -> f64 {
            if item == "bread" { 2.0 } else { 0.0 }
        }

        fn makes(&self, of: EntityRef) -> Option<String> {
            match of {
                EntityRef::Company(_) => Some("bread".to_string()), // the only company: a bakery
                _ => None,
            }
        }

        fn nation(&self, name: &str) -> f64 {
            if name == "population" {
                self.citizens.len() as f64
            } else {
                0.0
            }
        }

        fn balance(&self, of: EntityRef) -> f64 {
            match of {
                EntityRef::Citizen(id) => self.citizens.iter().find(|c| c.0 == id).unwrap().2,
                EntityRef::Company(_) => self.company_money,
                EntityRef::State => self.treasury,
            }
        }

        fn transfer(&mut self, from: EntityRef, to: EntityRef, amount: f64) -> f64 {
            let paid = amount.min(self.balance(from)).max(0.0);
            *self.money(from) -= paid;
            *self.money(to) += paid;
            paid
        }

        fn borrow(&mut self, who: EntityRef, amount: f64) -> f64 {
            if who != EntityRef::State || !self.state_can_borrow {
                return 0.0;
            }
            self.treasury += amount;
            self.state_debt += amount;
            amount
        }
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

    #[test]
    fn a_tax_moves_money_to_the_state() {
        let tax = laws(
            "
            - law: impôt
              rules:
                - entity: Citizen
                  pays: self.savings * 0.1
                  to: State
            ",
        );
        let mut world = TestWorld::new();

        let moved = tax.apply_payments(&mut world);

        assert_eq!(moved, vec![110.0]); // 10 + 0 + 100
        assert_eq!(world.treasury, 110.0);
        assert_eq!(world.balance(EntityRef::Citizen(3)), 900.0);
    }

    #[test]
    fn a_benefit_is_paid_to_the_targets_that_meet_the_condition() {
        let benefit = laws(
            "
            - law: aide aux enfants
              rules:
                - entity: State
                  pays: price.bread * 3
                  to: citizens
                  if: target.age < 16
            ",
        );
        let mut world = TestWorld::new();
        world.treasury = 100.0;

        benefit.apply_payments(&mut world);

        assert_eq!(world.balance(EntityRef::Citizen(2)), 6.0); // the only child: 3 breads at 2.0
        assert_eq!(world.treasury, 94.0);
    }

    #[test]
    fn a_payer_who_can_borrow_pays_in_full() {
        let benefit = laws(
            "
            - law: aide aux enfants
              rules:
                - entity: State
                  pays: price.bread * 3
                  to: citizens
                  if: target.age < 16
            ",
        );
        let mut world = TestWorld::new(); // the treasury is empty
        world.state_can_borrow = true;

        benefit.apply_payments(&mut world);

        assert_eq!(world.balance(EntityRef::Citizen(2)), 6.0);
        assert_eq!(world.state_debt, 6.0);
        assert_eq!(world.treasury, 0.0);
    }

    #[test]
    fn a_payer_short_of_money_pays_everyone_the_same_share() {
        let bonus = laws(
            "
            - law: prime
              rules:
                - entity: Company
                  pays: 40
                  to: employees
            ",
        );
        let mut world = TestWorld::new(); // the company has 50 but owes 2 × 40 = 80

        let moved = bonus.apply_payments(&mut world);

        assert_eq!(moved, vec![50.0]);
        assert_eq!(world.balance(EntityRef::Citizen(1)), 125.0); // 100 + 25
        assert_eq!(world.balance(EntityRef::Citizen(3)), 1025.0); // 1000 + 25
    }

    #[test]
    fn a_law_applies_only_between_its_years() {
        let tax = laws(
            "
            - law: impôt
              from_year: 2
              until_year: 3
              rules:
                - entity: Citizen
                  pays: 1
                  to: State
            ",
        );
        let mut world = TestWorld::new();

        world.day = 100; // year 1
        assert_eq!(tax.apply_payments(&mut world), vec![0.0]);
        world.day = 400; // year 2
        assert_eq!(tax.apply_payments(&mut world), vec![2.0]); // the child has no money
        world.day = 800; // year 3
        assert_eq!(tax.apply_payments(&mut world), vec![0.0]);
    }

    #[test]
    fn a_payment_every_week_is_made_on_the_seventh_day() {
        let tax = laws(
            "
            - law: impôt
              rules:
                - entity: Citizen
                  pays: 1
                  to: State
                  every: week
            ",
        );
        let mut world = TestWorld::new();

        world.day = 5;
        assert_eq!(tax.apply_payments(&mut world), vec![0.0]);
        world.day = 6;
        assert_eq!(tax.apply_payments(&mut world), vec![2.0]);
    }

    #[test]
    fn minimum_payment_is_the_highest_floor_that_applies() {
        let wages = laws(
            "
            - law: salaire minimum
              rules:
                - entity: Company
                  pays_at_least: price.bread * 2
                  to: employees
            - law: prime d'ancienneté
              rules:
                - entity: Company
                  pays_at_least: price.bread * 3
                  to: employees
                  if: target.age >= 50
            ",
        );
        let world = TestWorld::new();
        let company = EntityRef::Company(0);

        assert_eq!(
            wages.minimum_payment(&world, company, EntityRef::Citizen(1)),
            4.0
        );
        assert_eq!(
            wages.minimum_payment(&world, company, EntityRef::Citizen(3)),
            6.0
        );
        // Citizen 2 does not work for the company: no floor
        assert_eq!(
            wages.minimum_payment(&world, company, EntityRef::Citizen(2)),
            0.0
        );
    }

    #[test]
    fn sales_taxes_add_up_law_by_law() {
        let taxes = laws(
            "
            - law: TVA
              rules:
                - entity: Company
                  adds_to_price: price.bread * 0.2
                  to: State
            - law: salaire minimum
              rules:
                - entity: Company
                  pays_at_least: price.bread * 2
                  to: employees
            - law: taxe sur les riches
              rules:
                - entity: Company
                  adds_to_price: 0.5
                  to: State
                  if: target.treasury < 10
            ",
        );
        let mut world = TestWorld::new(); // bread costs 2.0, the treasury is empty
        let company = EntityRef::Company(0);

        assert_eq!(taxes.sales_taxes(&world, company), vec![0.4, 0.0, 0.5]);
        world.treasury = 100.0; // the condition no longer holds
        assert_eq!(taxes.sales_taxes(&world, company), vec![0.4, 0.0, 0.0]);
    }

    #[test]
    fn makes_leaves_out_the_companies_that_make_something_else() {
        let laws = laws(
            "
            - law: TVA du pain
              rules:
                - entity: Company
                  makes: bread
                  adds_to_price: 1
                  to: State
            - law: TVA de la farine
              rules:
                - entity: Company
                  makes: [flour, wheat]
                  adds_to_price: 1
                  to: State
            - law: prime des minotiers
              rules:
                - entity: Company
                  makes: flour
                  pays: 10
                  to: employees
            ",
        );
        let mut world = TestWorld::new(); // its only company makes bread

        assert_eq!(
            laws.sales_taxes(&world, EntityRef::Company(0)),
            vec![1.0, 0.0, 0.0]
        );
        assert_eq!(laws.apply_payments(&mut world), vec![0.0, 0.0, 0.0]);
    }

    #[test]
    fn cannot_forbids_the_action_when_the_condition_holds() {
        let protection = laws(
            "
            - law: protection des anciens
              rules:
                - entity: Company
                  cannot: fire
                  who: employees
                  if: target.age >= 50
            ",
        );
        let world = TestWorld::new();
        let company = EntityRef::Company(0);

        assert!(protection.allows(&world, company, Action::Fire, EntityRef::Citizen(1)));
        assert!(!protection.allows(&world, company, Action::Fire, EntityRef::Citizen(3)));
        assert!(Legislation::none().allows(&world, company, Action::Fire, EntityRef::Citizen(3)));
    }

    #[test]
    fn an_exemption_spares_the_entities_it_names_in_full_or_in_part() {
        let tax = "
            - law: impôt
              rules:
                - entity: Citizen
                  pays: self.savings * 0.1
                  to: State
            - law: aide aux anciens
              rules:
                - entity: Citizen
                  exempt_from: impôt
                  if: self.age >= 50
            ";
        let mut world = TestWorld::new();
        assert_eq!(laws(tax).apply_payments(&mut world), vec![10.0, 0.0]); // 10 + 0, not 100
        assert_eq!(world.balance(EntityRef::Citizen(3)), 1000.0);

        // Exempted from half of it, the elder pays 50; of two exemptions, the biggest counts
        let half = format!("{tax}      share: 0.5\n");
        let mut world = TestWorld::new();
        assert_eq!(laws(&half).apply_payments(&mut world), vec![60.0, 0.0]);
        let both = format!(
            "{half}            - law: autre aide
              rules:
                - entity: Citizen
                  exempt_from: impôt
                  share: 0.8
                  if: self.age >= 50
            "
        );
        let mut world = TestWorld::new();
        let moved = laws(&both).apply_payments(&mut world);
        assert!((moved[0] - 30.0).abs() < 1e-9); // 10, and 20 of the elder's 100
        assert_eq!(&moved[1..], &[0.0, 0.0]);
    }

    #[test]
    fn an_exemption_lowers_a_vat_and_a_floor_and_lifts_a_ban_only_in_full() {
        let aid = |share: &str| {
            laws(&format!(
                "
                - law: TVA
                  rules:
                    - entity: Company
                      adds_to_price: 1
                      to: State
                - law: salaire minimum
                  rules:
                    - entity: Company
                      pays_at_least: 2
                      to: employees
                - law: contrat
                  rules:
                    - entity: Company
                      cannot: fire
                      who: employees
                - law: aide
                  rules:
                    - entity: Company
                      exempt_from: TVA
                      share: {share}
                    - entity: Company
                      exempt_from: salaire minimum
                      share: {share}
                    - entity: Company
                      exempt_from: contrat
                      share: {share}
                "
            ))
        };
        let world = TestWorld::new();
        let (company, worker) = (EntityRef::Company(0), EntityRef::Citizen(1));

        let quarter = aid("0.25");
        assert_eq!(
            quarter.sales_taxes(&world, company),
            vec![0.75, 0.0, 0.0, 0.0]
        );
        assert_eq!(quarter.minimum_payment(&world, company, worker), 1.5);
        assert!(!quarter.allows(&world, company, Action::Fire, worker));

        let whole = aid("1");
        assert_eq!(whole.sales_taxes(&world, company), vec![0.0; 4]);
        assert_eq!(whole.minimum_payment(&world, company, worker), 0.0);
        assert!(whole.allows(&world, company, Action::Fire, worker));
    }

    #[test]
    fn a_price_ceiling_keeps_the_lowest_limit_and_only_a_whole_exemption_lifts_it() {
        let ceilings = |share: &str| {
            laws(&format!(
                "
                - law: taxe du pain
                  rules:
                    - entity: Company
                      makes: bread
                      sells_at_most: price.bread * 0.5
                - law: plafond
                  rules:
                    - entity: Company
                      sells_at_most: 3
                - law: aide
                  rules:
                    - entity: Company
                      exempt_from: taxe du pain
                      share: {share}
                "
            ))
        };
        let world = TestWorld::new(); // a bakery, and bread at 2.0
        let bakery = EntityRef::Company(0);
        assert_eq!(ceilings("0").price_ceiling(&world, bakery), Some(1.0));
        assert_eq!(ceilings("0.5").price_ceiling(&world, bakery), Some(1.0));
        assert_eq!(ceilings("1").price_ceiling(&world, bakery), Some(3.0));

        let mills_only = laws(
            "
            - law: plafond
              rules:
                - entity: Company
                  makes: flour
                  sells_at_most: 1
            ",
        );
        assert_eq!(mills_only.price_ceiling(&world, bakery), None);
    }
}
