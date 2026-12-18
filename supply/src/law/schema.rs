//! The legal vocabulary: every name a law may use. A law file is checked against it
//! when it is loaded, so a typo is caught before the simulation starts.
//!
//! To make something new governable, add its name here and give its value in the
//! world (`world/law_view.rs`).

/// The kinds of entities a rule can be about (`entity:`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntityKind {
    Citizen,
    Company,
    State,
}

impl EntityKind {
    pub const ALL: [EntityKind; 3] = [EntityKind::Citizen, EntityKind::Company, EntityKind::State];

    /// The name used in law files.
    pub fn name(&self) -> &'static str {
        match self {
            EntityKind::Citizen => "Citizen",
            EntityKind::Company => "Company",
            EntityKind::State => "State",
        }
    }

    pub fn from_name(name: &str) -> Option<EntityKind> {
        EntityKind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The numbers a law can read on this kind of entity: `self.<field>`, `target.<field>`.
    pub fn fields(&self) -> &'static [&'static str] {
        match self {
            EntityKind::Citizen => &[
                "age",
                "adult",
                "savings",
                "wage",
                "employed",
                "seeking",
                "days_employed",
                "hungry",
                "cold",
            ],
            EntityKind::Company => &[
                "money",
                "spare_money",
                "price",
                "cost",
                "wage",
                "debt",
                "workers",
                "private",
                "ownerless",
                "age",
                "profit",
                "wages",
                "credit",
                "rivals",
            ],
            EntityKind::State => &["treasury", "debt"],
        }
    }

    /// Every name allowed after `self.` or `target.`: the fields, plus the relations that
    /// start from this kind, which give a number of entities (`target.children`).
    pub fn names(&self) -> Vec<&'static str> {
        let mut names = self.fields().to_vec();
        for relation in Relation::ALL {
            if relation.starts_from() == Some(*self) {
                names.push(relation.name());
            }
        }
        names
    }
}

/// Links between entities, used in `to:` and `who:`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relation {
    /// From a company: the citizens it pays to work for it (not its owner)
    Employees,
    /// From a company: the citizen who owns it (nobody for a public company)
    Owner,
    /// From a company: the public company of its trade that would take it in, the one
    /// that sells the most, itself aside (none if no public company makes what it makes)
    Public,
    /// From a citizen: the company they work for
    Employer,
    /// From a citizen: their children who are not adults yet
    Children,
    /// From a citizen: their living parents
    Parents,
    /// From a citizen: their partner
    Partner,
    /// From anyone: every citizen
    Citizens,
    /// From anyone: every adult citizen
    Adults,
    /// From anyone: every company still open
    Companies,
    /// From anyone: the bank (none if the nation has no bank)
    Bank,
    /// From anyone: the State
    State,
}

impl Relation {
    pub const ALL: [Relation; 12] = [
        Relation::Employees,
        Relation::Owner,
        Relation::Public,
        Relation::Employer,
        Relation::Children,
        Relation::Parents,
        Relation::Partner,
        Relation::Citizens,
        Relation::Adults,
        Relation::Companies,
        Relation::Bank,
        Relation::State,
    ];

    /// The name used in law files.
    pub fn name(&self) -> &'static str {
        match self {
            Relation::Employees => "employees",
            Relation::Owner => "owner",
            Relation::Public => "public",
            Relation::Employer => "employer",
            Relation::Children => "children",
            Relation::Parents => "parents",
            Relation::Partner => "partner",
            Relation::Citizens => "citizens",
            Relation::Adults => "adults",
            Relation::Companies => "companies",
            Relation::Bank => "bank",
            Relation::State => "State",
        }
    }

    pub fn from_name(name: &str) -> Option<Relation> {
        Relation::ALL
            .into_iter()
            .find(|relation| relation.name() == name)
    }

    /// The kind of entity the relation starts from. None = any entity.
    pub fn starts_from(&self) -> Option<EntityKind> {
        match self {
            Relation::Employees | Relation::Owner | Relation::Public => Some(EntityKind::Company),
            Relation::Employer | Relation::Children | Relation::Parents | Relation::Partner => {
                Some(EntityKind::Citizen)
            }
            Relation::Citizens
            | Relation::Adults
            | Relation::Companies
            | Relation::Bank
            | Relation::State => None,
        }
    }

    /// The kind of entities it leads to (what `target.` means).
    pub fn target_kind(&self) -> EntityKind {
        match self {
            Relation::Employees
            | Relation::Owner
            | Relation::Children
            | Relation::Parents
            | Relation::Partner
            | Relation::Citizens
            | Relation::Adults => EntityKind::Citizen,
            Relation::Employer | Relation::Companies | Relation::Public | Relation::Bank => {
                EntityKind::Company
            }
            Relation::State => EntityKind::State,
        }
    }
}

/// Actions a law can forbid with `cannot:`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// A company lets one of its employees go
    Fire,
}

impl Action {
    pub const ALL: [Action; 1] = [Action::Fire];

    pub fn name(&self) -> &'static str {
        match self {
            Action::Fire => "fire",
        }
    }

    pub fn from_name(name: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|action| action.name() == name)
    }

    /// Who does the action.
    pub fn actor(&self) -> EntityKind {
        match self {
            Action::Fire => EntityKind::Company,
        }
    }

    /// To whom: `who:` must name this relation.
    pub fn targets(&self) -> Relation {
        match self {
            Action::Fire => Relation::Employees,
        }
    }
}

/// Items whose price a law can read: `price.bread`.
pub const ITEMS: [&str; 11] = [
    "bread",
    "flour",
    "wheat",
    "water",
    "salt",
    "logs",
    "firewood",
    "beer",
    "bran",
    "pork",
    "charcuterie",
];

/// Numbers about the whole nation: `nation.population`. `bank_rate` and `founding_rate`
/// are the bank's yearly rates (0.05 = 5 %) for a loan for wages or inputs and for a
/// loan that founds a company. The last five are statistics of the last year closed
/// (today's for unemployment): see `world/accounts.rs`, whose other statistics only the
/// logs read.
pub const NATION_FIELDS: [&str; 22] = [
    "population",
    "adults",
    "children",
    "unemployed",
    "seekers",
    "workers",
    "wage",
    "money",
    "savings",
    "loans",
    "happiness",
    "companies",
    "private_companies",
    "year",
    "winter",
    "bank_rate",
    "founding_rate",
    "gdp_per_capita",
    "inflation",
    "unemployment_rate",
    "budget_balance",
    "public_debt_ratio",
];

/// The sales that `adds_to_price` can tax: what a company sells to citizens,
/// the tax going to the State.
pub fn has_sales(entity: EntityKind, targets: Relation) -> bool {
    entity == EntityKind::Company && targets == Relation::State
}

/// The payments of the world that `pays_at_least` can set a floor on:
/// only wages, paid by a company to its employees.
pub fn has_payments(entity: EntityKind, targets: Relation) -> bool {
    entity == EntityKind::Company && targets == Relation::Employees
}
