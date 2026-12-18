//! The statistics of the year, as statistical offices define them: the national accounts
//! of the UN, unemployment as the ILO counts it, prices, public finances as Maastricht
//! counts them, demography (INED) and inequality (INSEE).
//!
//! The nation adds up the flows of the year day by day (`Accounts`) and closes the year
//! on its last day. The figures of that year (`Statistics`) then stay published until
//! the next year closes, as real statistics do. Life expectancy, infant mortality,
//! fertility and the age at first union pool the last ten years, as statistical offices
//! do for small populations: a hundred citizens die too rarely for one year to tell.
//! Laws read five statistics (see law_view.rs); the logs read them all. Nothing here
//! changes the world.

use std::collections::{BTreeMap, VecDeque};

use super::economy::{BEER, BREAD, CHARCUTERIE, FIREWOOD, WHEAT};
use super::nation::Nation;
use super::people::{Gender, Hunger, WOOD_PER_HOUSEHOLD, yearly_death_chance};
use crate::calendar::{DAYS_PER_YEAR, WINTER_LENGTH};
use crate::law::EntityRef;

/// The goods households buy, in the order of the price index.
const CONSUMER_GOODS: [u32; 4] = [BREAD, FIREWOOD, BEER, CHARCUTERIE];
const CHARCUTERIE_GOOD: usize = 3;

/// The age groups of the life table: 0, 1 to 4, 5 to 9... 75 to 79, and 80 or more.
const AGE_GROUPS: [u32; 18] = [
    0, 1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80,
];

/// Life expectancy, infant mortality, fertility and the age at first union pool this many
/// years.
pub const DEMOGRAPHY_YEARS: usize = 10;

/// An age group counts in the life table and in fertility only with this many years
/// lived in it over the period: one death or birth in a group nobody lived in for long
/// would make an absurd rate.
const MIN_EXPOSURE_YEARS: f64 = 5.0;

/// Mothers are counted by age group of 5 years, from 15 to 49.
const MOTHER_GROUPS: usize = 7;
const FIRST_MOTHER_AGE: u32 = 15;

/// Historians measure how well a wage lives by what it buys of a family's bare needs
/// (Robert Allen's welfare ratio). Here: a family of four, a bread a day each, and the
/// wood of a household for the winter.
const FAMILY_SIZE: f64 = 4.0;

/// A household's consumption units (the modified OECD scale that INSEE uses): 1 for its
/// first member, 0.5 for each other person aged 14 or more, 0.3 for each younger child.
const FIRST_MEMBER_UNITS: f64 = 1.0;
const OTHER_MEMBER_UNITS: f64 = 0.5;
const CHILD_UNITS: f64 = 0.3;
const CHILD_UNITS_BELOW: u32 = 14;

/// Below 60 % of the median standard of living, a citizen is poor (the EU's threshold).
const POVERTY_LINE: f64 = 0.6;

/// Every statistic the logs can read, as `nation.<name>`. Laws see only those that are
/// also in the law vocabulary (`NATION_FIELDS`).
pub const STATISTICS: [&str; 36] = [
    "gdp",
    "real_gdp",
    "gdp_growth",
    "gdp_per_capita",
    "gdp_per_capita_breads",
    "wage_share",
    "cpi",
    "inflation",
    "money_supply",
    "money_velocity",
    "real_interest_rate",
    "credit_ratio",
    "unemployment_rate",
    "employment_rate",
    "real_wage",
    "median_wage",
    "welfare_ratio",
    "disposable_income",
    "gini_income",
    "gini_wealth",
    "poverty_rate",
    "food_insecurity",
    "undernourishment",
    "tax_ratio",
    "budget_balance",
    "public_debt_ratio",
    "birth_rate",
    "death_rate",
    "infant_mortality",
    "life_expectancy",
    "fertility",
    "union_age",
    "firm_creation_rate",
    "firm_failure_rate",
    "wheat_stock_days",
    "meat_per_capita",
];

/// The flows of the year so far, added up day by day.
#[derive(Clone, Debug, Default)]
pub struct Accounts {
    /// What households bought of each consumer good: the quantity, and the money paid,
    /// VAT included
    pub quantities: [f64; CONSUMER_GOODS.len()],
    pub spending: [f64; CONSUMER_GOODS.len()],
    /// The VAT in that money
    pub vat: f64,
    /// Wages paid to the citizens, owners included, and the owners' share of the profits
    pub wages: f64,
    pub owners_share: f64,
    /// Money the laws moved to and from the citizens, and to and from the State
    pub to_citizens: f64,
    pub from_citizens: f64,
    pub to_state: f64,
    pub from_state: f64,
    /// Interest the State paid on its debt
    pub state_interest: f64,
    /// Wheat the companies bought: what the nation uses
    pub wheat_bought: f64,
    /// What the goods and the work in progress of the companies cost, on the 1st of January
    pub inventories_at_start: f64,

    /// Days of the year so far, and the citizens counted each day: everyone, by age group,
    /// the women of each mothers' age group, the hungry and the thin (or worse)
    pub days: f64,
    pub person_days: f64,
    pub age_days: [f64; AGE_GROUPS.len()],
    pub mother_days: [f64; MOTHER_GROUPS],
    pub hungry_days: f64,
    pub thin_days: f64,
    /// Days lived by adults, days worked, days spent looking for work; and the wage of
    /// each day worked and paid
    pub adult_days: f64,
    pub worker_days: f64,
    pub seeker_days: f64,
    pub wages_paid: Vec<f64>,
    /// Sums over the days: the money of the citizens and companies, the average wage,
    /// the open companies
    pub money_days: f64,
    pub wage_days: f64,
    pub company_days: f64,

    /// Births, by the mother's age group; deaths, by age group; first unions, and the
    /// ages of the women at them
    pub births: f64,
    pub births_by_mother: [f64; MOTHER_GROUPS],
    pub deaths: [f64; AGE_GROUPS.len()],
    pub first_unions: f64,
    pub first_union_ages: f64,
    /// Companies founded; companies that failed: their owner left them, unpaid, or they
    /// could not pay back a loan
    pub founded: f64,
    pub failures: f64,
}

/// The figures of the last year closed: they stay the same until the next one closes.
/// All of them are 0 during the first year.
#[derive(Clone, Debug, Default)]
pub struct Statistics {
    /// GDP by expenditure: household consumption, VAT included, and the change in the
    /// companies' inventories, at what they cost. This world has no investment, no public
    /// purchases and no foreign trade.
    pub gdp: f64,
    /// GDP in the prices of year 1 (deflated by the consumer price index), and its growth
    pub real_gdp: f64,
    pub gdp_growth: f64,
    /// GDP per inhabitant (average population of the year), in money and in breads a day
    pub gdp_per_capita: f64,
    pub gdp_per_capita_breads: f64,
    /// Wages over the value added (GDP less VAT)
    pub wage_share: f64,
    /// Consumer price index, 100 in year 1: a chained Laspeyres index, each year weighted
    /// by what households spent on each good the year before. Inflation: its change.
    pub cpi: f64,
    pub inflation: f64,
    /// Money of the citizens and of the companies, the bank aside (on average over the
    /// year), and how many times GDP it makes
    pub money_supply: f64,
    pub money_velocity: f64,
    /// The bank's rate less inflation
    pub real_interest_rate: f64,
    /// What the companies owe the bank, over GDP
    pub credit_ratio: f64,
    /// Unemployment as the ILO counts it: the days spent looking for work, over the days
    /// spent working or looking for work. The employment rate: the days worked, over the
    /// days lived by adults.
    pub unemployment_rate: f64,
    pub employment_rate: f64,
    /// The average wage of the year in the prices of year 1
    pub real_wage: f64,
    /// The median of the wages paid in the year, each day worked counting once: an owner
    /// who works unpaid does not count
    pub median_wage: f64,
    /// A year of the average wage over a year of bread for a family of four and the
    /// wood of its winter
    pub welfare_ratio: f64,
    /// Wages, owners' share and law payments received, less law payments made, per
    /// inhabitant
    pub disposable_income: f64,
    /// Gini of the standard of living (a household's disposable income over its
    /// consumption units, for each of its members), and of the households' savings
    pub gini_income: f64,
    pub gini_wealth: f64,
    /// Share of the citizens below 60 % of the median standard of living
    pub poverty_rate: f64,
    /// Share of the citizens who are hungry, and who are thin or worse (average of the year)
    pub food_insecurity: f64,
    pub undernourishment: f64,
    /// Taxes (law payments to the State, VAT) over GDP; the State's balance (taxes less
    /// its law payments and interest) over GDP, negative for a deficit; its debt over GDP
    pub tax_ratio: f64,
    pub budget_balance: f64,
    pub public_debt_ratio: f64,
    /// Births and deaths of the year per 1 000 inhabitants
    pub birth_rate: f64,
    pub death_rate: f64,
    /// Over the last ten years (see `DEMOGRAPHY_YEARS`), from a period life table: the
    /// chance per 1 000 to die before 1 year, and the life expectancy at birth
    pub infant_mortality: f64,
    pub life_expectancy: f64,
    /// Children per woman with the birth rates by age of the last ten years (total
    /// fertility rate)
    pub fertility: f64,
    /// Average age of the women who formed their first couple in the last ten years
    pub union_age: f64,
    /// Companies founded, and companies that failed, per open company
    pub firm_creation_rate: f64,
    pub firm_failure_rate: f64,
    /// Wheat in stock at the end of the year, in days of what the nation uses
    pub wheat_stock_days: f64,
    /// Charcuterie the households bought in the year, in kilos per inhabitant (as the
    /// FAO counts meat)
    pub meat_per_capita: f64,
    /// For the next price index: the average price paid for each consumer good, and its
    /// share of household spending
    pub consumer_prices: [f64; CONSUMER_GOODS.len()],
    pub spending_shares: [f64; CONSUMER_GOODS.len()],
}

impl Accounts {
    /// Households bought `quantity` of a consumer good at `price` each, of which `tax`
    /// is VAT.
    pub fn count_purchase(&mut self, item: u32, quantity: f64, price: f64, tax: f64) {
        if let Some(good) = CONSUMER_GOODS.iter().position(|&good| good == item) {
            self.quantities[good] += quantity;
            self.spending[good] += quantity * price;
            self.vat += quantity * tax;
        }
    }

    /// A child is born to a mother of that age.
    pub fn count_birth(&mut self, mother_age: u32) {
        self.births += 1.0;
        if let Some(group) = mother_group(mother_age) {
            self.births_by_mother[group] += 1.0;
        }
    }

    /// A citizen of that age dies.
    pub fn count_death(&mut self, age: u32) {
        self.deaths[age_group(age)] += 1.0;
    }

    /// A woman forms her first couple at that age (in years and days).
    pub fn count_first_union(&mut self, age: f64) {
        self.first_unions += 1.0;
        self.first_union_ages += age;
    }
}

impl Nation {
    /// What the goods and the work in progress of all the companies cost to make.
    pub fn inventory_value(&self) -> f64 {
        self.companies
            .iter()
            .map(|company| company.stock_cost + company.work_cost)
            .sum()
    }

    /// Money moved by a law: it counts in the flows of the citizens and of the State, and
    /// in the income of the citizen who receives or pays it.
    pub(super) fn count_transfer(&mut self, from: EntityRef, to: EntityRef, amount: f64) {
        for (entity, received) in [(from, -amount), (to, amount)] {
            match entity {
                EntityRef::Citizen(id) => {
                    if received > 0.0 {
                        self.accounts.to_citizens += received;
                    } else {
                        self.accounts.from_citizens -= received;
                    }
                    if let Ok(index) = self.citizens.binary_search_by_key(&id, |c| c.id) {
                        self.citizens[index].income += received;
                    }
                }
                EntityRef::State if received > 0.0 => self.accounts.to_state += received,
                EntityRef::State => self.accounts.from_state -= received,
                EntityRef::Company(_) => {}
            }
        }
    }

    /// Every evening, the day counts in the year: who lives, by age; who is hungry; who
    /// works, for what wage, and who looks for work; the money in hand, the average wage,
    /// the open companies.
    pub fn observe_day(&mut self) {
        let today = self.day;
        let bread_price = self.bread_price();
        let money = self.money_supply();
        let wage = self.average_wage();
        let companies = self.open_companies() as f64;
        let accounts = &mut self.accounts;
        accounts.days += 1.0;
        for citizen in &self.citizens {
            let age = citizen.age(today);
            accounts.person_days += 1.0;
            accounts.age_days[age_group(age)] += 1.0;
            if citizen.gender == Gender::Female {
                if let Some(group) = mother_group(age) {
                    accounts.mother_days[group] += 1.0;
                }
            }
            let hunger = citizen.hunger(today);
            if hunger >= Hunger::Hungry {
                accounts.hungry_days += 1.0;
            }
            if hunger >= Hunger::Thin {
                accounts.thin_days += 1.0;
            }
            if citizen.is_adult(today) {
                accounts.adult_days += 1.0;
            }
            if citizen.employer.is_some() {
                accounts.worker_days += 1.0;
                if citizen.wage_today > 0.0 {
                    accounts.wages_paid.push(citizen.wage_today);
                }
            } else if citizen.is_seeking_work(today, bread_price) {
                accounts.seeker_days += 1.0;
            }
        }
        accounts.money_days += money;
        accounts.wage_days += wage;
        accounts.company_days += companies;
    }

    /// The money of the citizens and of the companies, the bank aside: what they can spend.
    pub fn money_supply(&self) -> f64 {
        let citizens: f64 = self.citizens.iter().map(|c| c.bank_account.balance).sum();
        let companies: f64 = self
            .companies
            .iter()
            .filter(|company| !company.is_bank())
            .map(|company| company.bank_account.balance)
            .sum();
        citizens + companies
    }

    /// On the last day of the year, after everything else: the year's figures are worked
    /// out and published, and the next year starts counting.
    pub fn close_year(&mut self) {
        let mut year = std::mem::take(&mut self.accounts);
        let last = &self.statistics;
        let days = year.days.max(1.0);
        let population = year.person_days / days;
        let mut s = Statistics::default();

        // Prices: the average price paid for each good, last year's if nobody bought any.
        // The index follows each price, weighted by last year's spending on the good.
        let first_year = last.cpi == 0.0;
        for good in 0..CONSUMER_GOODS.len() {
            s.consumer_prices[good] = if year.quantities[good] > 0.0 {
                year.spending[good] / year.quantities[good]
            } else {
                last.consumer_prices[good]
            };
        }
        let spending: f64 = year.spending.iter().sum();
        s.spending_shares = year.spending.map(|amount| ratio(amount, spending));
        s.cpi = if first_year {
            100.0
        } else {
            last.cpi
                * price_change(
                    &last.consumer_prices,
                    &s.consumer_prices,
                    &last.spending_shares,
                )
        };
        s.inflation = if first_year {
            0.0
        } else {
            ratio(s.cpi, last.cpi) - 1.0
        };

        // Production
        let inventories = self.inventory_value();
        s.gdp = spending + inventories - year.inventories_at_start;
        s.real_gdp = ratio(s.gdp * 100.0, s.cpi);
        s.gdp_growth = if last.real_gdp > 0.0 {
            s.real_gdp / last.real_gdp - 1.0
        } else {
            0.0
        };
        s.gdp_per_capita = ratio(s.gdp, population);
        let bread_price = s.consumer_prices[0];
        s.gdp_per_capita_breads = ratio(s.gdp_per_capita, bread_price * DAYS_PER_YEAR as f64);
        s.wage_share = ratio(year.wages, s.gdp - year.vat);

        // Money and credit
        s.money_supply = year.money_days / days;
        s.money_velocity = ratio(s.gdp, s.money_supply);
        s.real_interest_rate = self.rates.bank - s.inflation;
        s.credit_ratio = ratio(self.loans(), s.gdp);

        // Work and standard of living
        s.unemployment_rate = ratio(year.seeker_days, year.seeker_days + year.worker_days);
        s.employment_rate = ratio(year.worker_days, year.adult_days);
        let average_wage = year.wage_days / days;
        s.real_wage = ratio(average_wage * 100.0, s.cpi);
        s.median_wage = median(std::mem::take(&mut year.wages_paid));
        let family_needs = FAMILY_SIZE * DAYS_PER_YEAR as f64 * bread_price
            + WOOD_PER_HOUSEHOLD * WINTER_LENGTH as f64 * s.consumer_prices[1];
        s.welfare_ratio = ratio(average_wage * DAYS_PER_YEAR as f64, family_needs);
        let disposable = year.wages + year.owners_share + year.to_citizens - year.from_citizens;
        s.disposable_income = ratio(disposable, population);
        let (gini_income, poverty_rate) = self.income_distribution();
        s.gini_income = gini_income;
        s.poverty_rate = poverty_rate;
        s.gini_wealth = self.wealth_distribution();
        s.food_insecurity = ratio(year.hungry_days, year.person_days);
        s.undernourishment = ratio(year.thin_days, year.person_days);

        // Public finances
        let taxes = year.to_state + year.vat;
        let public_spending = year.from_state + year.state_interest;
        s.tax_ratio = ratio(taxes, s.gdp);
        s.budget_balance = ratio(taxes - public_spending, s.gdp);
        s.public_debt_ratio = ratio(self.state_debt, s.gdp);

        // Demography: the year's births and deaths, and the rest over the last ten years
        let deaths: f64 = year.deaths.iter().sum();
        s.birth_rate = 1000.0 * ratio(year.births, population);
        s.death_rate = 1000.0 * ratio(deaths, population);
        self.past_years.push_back(year.clone());
        if self.past_years.len() > DEMOGRAPHY_YEARS {
            self.past_years.pop_front();
        }
        let pooled = demography(&self.past_years);
        s.infant_mortality = 1000.0 * infant_death_chance(&pooled.deaths, &pooled.age_days);
        s.life_expectancy = life_expectancy(&pooled.deaths, &pooled.age_days);
        s.fertility = fertility(&pooled.births_by_mother, &pooled.mother_days);
        s.union_age = if pooled.first_unions > 0.0 {
            pooled.first_union_ages / pooled.first_unions
        } else {
            f64::NAN // no first union: no age to give
        };

        // Companies
        let companies = year.company_days / days;
        s.firm_creation_rate = ratio(year.founded, companies);
        s.firm_failure_rate = ratio(year.failures, companies);
        let wheat: f64 = self
            .companies
            .iter()
            .filter(|company| !company.closed)
            .map(|company| company.inventory.get(WHEAT))
            .sum();
        s.wheat_stock_days = ratio(wheat, year.wheat_bought / days);
        s.meat_per_capita = ratio(year.quantities[CHARCUTERIE_GOOD], population);

        // The next year starts from the inventories of today, and nobody has earned anything
        self.statistics = s;
        self.accounts.inventories_at_start = inventories;
        for citizen in &mut self.citizens {
            citizen.income = 0.0;
        }
    }

    /// A statistic by its name (see `STATISTICS`): the last year's.
    pub fn statistic(&self, name: &str) -> f64 {
        let s = &self.statistics;
        match name {
            "gdp" => s.gdp,
            "real_gdp" => s.real_gdp,
            "gdp_growth" => s.gdp_growth,
            "gdp_per_capita" => s.gdp_per_capita,
            "gdp_per_capita_breads" => s.gdp_per_capita_breads,
            "wage_share" => s.wage_share,
            "cpi" => s.cpi,
            "inflation" => s.inflation,
            "money_supply" => s.money_supply,
            "money_velocity" => s.money_velocity,
            "real_interest_rate" => s.real_interest_rate,
            "credit_ratio" => s.credit_ratio,
            "unemployment_rate" => s.unemployment_rate,
            "employment_rate" => s.employment_rate,
            "real_wage" => s.real_wage,
            "median_wage" => s.median_wage,
            "welfare_ratio" => s.welfare_ratio,
            "disposable_income" => s.disposable_income,
            "gini_income" => s.gini_income,
            "gini_wealth" => s.gini_wealth,
            "poverty_rate" => s.poverty_rate,
            "food_insecurity" => s.food_insecurity,
            "undernourishment" => s.undernourishment,
            "tax_ratio" => s.tax_ratio,
            "budget_balance" => s.budget_balance,
            "public_debt_ratio" => s.public_debt_ratio,
            "birth_rate" => s.birth_rate,
            "death_rate" => s.death_rate,
            "infant_mortality" => s.infant_mortality,
            "life_expectancy" => s.life_expectancy,
            "fertility" => s.fertility,
            "union_age" => s.union_age,
            "firm_creation_rate" => s.firm_creation_rate,
            "firm_failure_rate" => s.firm_failure_rate,
            "wheat_stock_days" => s.wheat_stock_days,
            "meat_per_capita" => s.meat_per_capita,
            _ => 0.0,
        }
    }

    /// The households, each as the positions of its members (see `household_head`), in
    /// the order of their head's id.
    pub fn households(&self) -> Vec<Vec<usize>> {
        let index_by_id = self.index_by_id();
        let mut households: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for index in 0..self.citizens.len() {
            let head = self.household_head(index, &index_by_id);
            households.entry(head).or_default().push(index);
        }
        households.into_values().collect()
    }

    /// The Gini coefficient of the standard of living, and the poverty rate. A household's
    /// standard of living is its disposable income of the year over its consumption units;
    /// each member counts once.
    fn income_distribution(&self) -> (f64, f64) {
        let today = self.day;
        let mut living_standards = Vec::new();
        for members in self.households() {
            let income: f64 = members.iter().map(|&i| self.citizens[i].income).sum();
            let mut ages: Vec<u32> = members
                .iter()
                .map(|&i| self.citizens[i].age(today))
                .collect();
            ages.sort_by(|a, b| b.cmp(a)); // the eldest counts first
            let units: f64 = ages
                .iter()
                .enumerate()
                .map(|(rank, &age)| match rank {
                    0 => FIRST_MEMBER_UNITS,
                    _ if age >= CHILD_UNITS_BELOW => OTHER_MEMBER_UNITS,
                    _ => CHILD_UNITS,
                })
                .sum();
            for _ in &members {
                living_standards.push(income / units);
            }
        }
        let poverty_line = POVERTY_LINE * median(living_standards.clone());
        let poor = living_standards
            .iter()
            .filter(|&&standard| standard < poverty_line)
            .count();
        let poverty_rate = ratio(poor as f64, living_standards.len() as f64);
        (gini(living_standards), poverty_rate)
    }

    /// The Gini coefficient of the households' savings.
    fn wealth_distribution(&self) -> f64 {
        let wealth: Vec<f64> = self
            .households()
            .iter()
            .map(|members| {
                members
                    .iter()
                    .map(|&i| self.citizens[i].bank_account.balance)
                    .sum()
            })
            .collect();
        gini(wealth)
    }
}

/// `a / b`, or 0 when `b` is not positive.
fn ratio(a: f64, b: f64) -> f64 {
    if b > 0.0 { a / b } else { 0.0 }
}

/// Position of an age in `AGE_GROUPS`.
fn age_group(age: u32) -> usize {
    AGE_GROUPS
        .iter()
        .rposition(|&start| age >= start)
        .unwrap_or(0)
}

/// Mothers' age group of an age, if from 15 to 49.
fn mother_group(age: u32) -> Option<usize> {
    let group = (age.checked_sub(FIRST_MOTHER_AGE)? / 5) as usize;
    (group < MOTHER_GROUPS).then_some(group)
}

/// How much the prices moved since last year: each good's price change, weighted by its
/// share of last year's spending. A good bought neither year keeps its price.
fn price_change(last: &[f64], now: &[f64], weights: &[f64]) -> f64 {
    let mut change = 0.0;
    let mut weight = 0.0;
    for good in 0..last.len() {
        if last[good] > 0.0 && weights[good] > 0.0 {
            change += weights[good] * now[good] / last[good];
            weight += weights[good];
        }
    }
    if weight > 0.0 { change / weight } else { 1.0 }
}

/// The demographic counts of these years added up: deaths and person-days by age, births
/// and women by mothers' age, first unions.
fn demography(years: &VecDeque<Accounts>) -> Accounts {
    let mut total = Accounts::default();
    for year in years {
        for group in 0..AGE_GROUPS.len() {
            total.deaths[group] += year.deaths[group];
            total.age_days[group] += year.age_days[group];
        }
        for group in 0..MOTHER_GROUPS {
            total.births_by_mother[group] += year.births_by_mother[group];
            total.mother_days[group] += year.mother_days[group];
        }
        total.first_unions += year.first_unions;
        total.first_union_ages += year.first_union_ages;
    }
    total
}

/// The chance to die before 1 year, from the death rate of the babies: as in the life
/// table, a baby who dies lives 0.3 of a year. NaN when babies lived too little.
fn infant_death_chance(
    deaths: &[f64; AGE_GROUPS.len()],
    age_days: &[f64; AGE_GROUPS.len()],
) -> f64 {
    let exposure = age_days[0] / DAYS_PER_YEAR as f64;
    if exposure < MIN_EXPOSURE_YEARS {
        return f64::NAN;
    }
    let rate = deaths[0] / exposure;
    rate / (1.0 + 0.7 * rate)
}

/// Life expectancy at birth with these deaths and these person-days by age group (an
/// abridged period life table). In each group, the death rate gives the share who die
/// there; those who die live half the group, a baby 0.3 of a year. A group where people
/// lived too little takes the base risk of the mortality table (`yearly_death_chance`).
fn life_expectancy(deaths: &[f64; AGE_GROUPS.len()], age_days: &[f64; AGE_GROUPS.len()]) -> f64 {
    let mut alive = 1.0;
    let mut years = 0.0;
    for (group, &start) in AGE_GROUPS.iter().enumerate() {
        let exposure = age_days[group] / DAYS_PER_YEAR as f64;
        let base_rate = -(1.0 - yearly_death_chance(start)).ln();
        let observed =
            exposure >= MIN_EXPOSURE_YEARS && (deaths[group] > 0.0 || group + 1 < AGE_GROUPS.len());
        let rate = if observed {
            deaths[group] / exposure
        } else {
            base_rate
        };
        let Some(&next) = AGE_GROUPS.get(group + 1) else {
            // The last group is open: its survivors live 1 / rate years on average
            years += alive / rate;
            break;
        };
        let width = (next - start) as f64;
        let lived = if start == 0 { 0.3 } else { width / 2.0 };
        let dying = alive * (width * rate / (1.0 + (width - lived) * rate)).min(1.0);
        years += width * (alive - dying) + lived * dying;
        alive -= dying;
    }
    years
}

/// Children per woman: the sum of the year's birth rates by mother's age (each over a
/// group of 5 years of age).
fn fertility(births: &[f64; MOTHER_GROUPS], mother_days: &[f64; MOTHER_GROUPS]) -> f64 {
    births
        .iter()
        .zip(mother_days)
        .map(|(&births, &days)| {
            let exposure = days / DAYS_PER_YEAR as f64;
            if exposure >= MIN_EXPOSURE_YEARS {
                5.0 * births / exposure
            } else {
                0.0
            }
        })
        .sum()
}

/// The median of these numbers (0 if there are none).
fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let middle = values.len() / 2;
    if values.len() % 2 == 1 {
        values[middle]
    } else {
        (values[middle - 1] + values[middle]) / 2.0
    }
}

/// The Gini coefficient: 0 when all have the same, near 1 when one has everything. A
/// negative amount counts as 0.
fn gini(values: Vec<f64>) -> f64 {
    let mut values: Vec<f64> = values.into_iter().map(|value| value.max(0.0)).collect();
    values.sort_by(|a, b| a.total_cmp(b));
    let n = values.len() as f64;
    let total: f64 = values.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let ranked: f64 = values
        .iter()
        .enumerate()
        .map(|(rank, value)| (rank + 1) as f64 * value)
        .sum();
    2.0 * ranked / (n * total) - (n + 1.0) / n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::law::Legislation;
    use crate::world::people::Gender;

    /// A nation of two single adults aged 30 (ids 1 and 2), two households, no company.
    fn two_singles() -> Nation {
        let mut nation = Nation::new(1, "Test");
        nation.add_citizen(30, Gender::Female);
        nation.add_citizen(30, Gender::Male);
        nation
    }

    /// A year in which `people` citizens each ate a bread a day at `price`.
    fn year_of_bread(nation: &mut Nation, people: f64, price: f64) {
        nation.accounts.days = DAYS_PER_YEAR as f64;
        nation.accounts.person_days = people * DAYS_PER_YEAR as f64;
        nation
            .accounts
            .count_purchase(BREAD, people * DAYS_PER_YEAR as f64, price, 0.0);
    }

    #[test]
    fn gdp_counts_what_households_bought_and_prices_follow_their_basket() {
        let mut nation = two_singles();
        year_of_bread(&mut nation, 2.0, 1.0);
        nation.close_year();

        // 730 breads at 1.0: a bread a day each
        let year_1 = &nation.statistics;
        assert!((year_1.gdp - 730.0).abs() < 1e-9);
        assert!((year_1.gdp_per_capita - 365.0).abs() < 1e-9);
        assert!((year_1.gdp_per_capita_breads - 1.0).abs() < 1e-9);
        assert_eq!(year_1.cpi, 100.0);
        assert_eq!(year_1.inflation, 0.0);

        // The next year, bread costs 1.1: prices up 10 %, the same bread in volume
        year_of_bread(&mut nation, 2.0, 1.1);
        nation.close_year();
        let year_2 = &nation.statistics;
        assert!((year_2.cpi - 110.0).abs() < 1e-9);
        assert!((year_2.inflation - 0.1).abs() < 1e-9);
        assert!((year_2.real_gdp - 730.0).abs() < 1e-9);
        assert!(year_2.gdp_growth.abs() < 1e-9);
    }

    #[test]
    fn charcuterie_counts_in_gdp_and_in_the_meat_each_inhabitant_eats() {
        let mut nation = two_singles();
        year_of_bread(&mut nation, 2.0, 1.0);
        nation.accounts.count_purchase(CHARCUTERIE, 10.0, 3.0, 0.0);
        nation.close_year();

        assert!((nation.statistics.gdp - 760.0).abs() < 1e-9);
        assert!((nation.statistics.meat_per_capita - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_household_s_standard_of_living_is_its_income_over_its_consumption_units() {
        let mut nation = two_singles();
        nation.citizens[0].income = 100.0;
        nation.citizens[1].income = 0.0;
        let (gini, poverty) = nation.income_distribution();
        // One has all, the other nothing; the median is 50: the one with 0 is poor
        assert!((gini - 0.5).abs() < 1e-9);
        assert!((poverty - 0.5).abs() < 1e-9);

        // A couple with a child of 2: 1 + 0.5 + 0.3 units for 180, 100 each
        nation.citizens[0].partner_id = Some(2);
        nation.citizens[1].partner_id = Some(1);
        nation.citizens[1].income = 80.0;
        nation.add_child(
            1,
            2,
            Default::default(),
            &mut rand::SeedableRng::seed_from_u64(1),
        );
        nation.day = 2 * DAYS_PER_YEAR;
        let (gini, poverty) = nation.income_distribution();
        assert_eq!(nation.households().len(), 1);
        assert!(gini.abs() < 1e-9);
        assert_eq!(poverty, 0.0);
    }

    #[test]
    fn money_moved_by_a_law_counts_in_the_income_of_who_receives_and_who_pays_it() {
        let mut nation = two_singles();
        nation.citizens[0].bank_account.balance = 10.0;
        let laws = Legislation::parse(
            "- law: impôt
  rules:
    - entity: Citizen
      pays: 1
      to: State
- law: aide
  rules:
    - entity: State
      pays: 0.5
      to: citizens",
        )
        .unwrap();

        laws.apply_payments(&mut nation);

        // Each pays 1 to the State if they can, and gets 0.5 back
        assert!((nation.citizens[0].income - (-1.0 + 0.5)).abs() < 1e-9);
        assert!((nation.accounts.to_state - 2.0).abs() < 1e-9);
        assert!((nation.accounts.from_state - 1.0).abs() < 1e-9);
        assert!((nation.accounts.to_citizens - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_simulated_year_publishes_its_statistics_on_its_last_day() {
        let mut rng = rand::SeedableRng::seed_from_u64(7);
        let mut nation =
            crate::world::create_nation(60, &mut rng, crate::world::GeneRng::default());
        let laws = Legislation::parse(include_str!("../../laws/default.yaml")).unwrap();
        for day in 0..DAYS_PER_YEAR {
            nation.day = day;
            assert_eq!(nation.statistics.cpi, 0.0); // nothing published yet
            nation.run_day(&laws, &mut rng, &mut Default::default());
        }
        let year = &nation.statistics;
        assert_eq!(year.cpi, 100.0);
        assert!(year.gdp > 0.0);
        assert!(
            year.gdp_per_capita_breads > 0.5,
            "{}",
            year.gdp_per_capita_breads
        );
        assert!(
            (10.0..80.0).contains(&year.life_expectancy),
            "{}",
            year.life_expectancy
        );
        assert!((0.0..1.0).contains(&year.wage_share));
        assert!(year.money_supply > 0.0);
        assert_eq!(nation.accounts.days, 0.0); // the next year starts
        assert!(nation.citizens.iter().all(|c| c.income == 0.0));
        assert!((0.0..=1.0).contains(&year.unemployment_rate));
        assert!(year.median_wage > 0.0);
    }

    #[test]
    fn the_gini_coefficient_is_0_for_equals_and_near_1_when_one_has_everything() {
        assert_eq!(gini(vec![5.0, 5.0, 5.0, 5.0]), 0.0);
        assert!((gini(vec![0.0, 0.0, 0.0, 10.0]) - 0.75).abs() < 1e-12);
        assert_eq!(gini(vec![]), 0.0);
        assert_eq!(gini(vec![-3.0, 0.0]), 0.0); // nothing to share
    }

    #[test]
    fn unemployment_and_the_median_wage_count_each_day_of_the_year() {
        // A worker paid 2 a day all year; a job seeker who finds a job paid 1 after 100
        // days; an owner who works unpaid all year
        let mut nation = two_singles();
        nation.add_citizen(40, Gender::Male);
        for citizen in &mut nation.citizens {
            citizen.genome = crate::world::genome::Genome::default(); // looks for work
            citizen.employer = Some(0);
        }
        nation.citizens[0].wage_today = 2.0;
        nation.citizens[1].employer = None;
        for day in 0..DAYS_PER_YEAR {
            if day == 100 {
                nation.citizens[1].employer = Some(0);
                nation.citizens[1].wage_today = 1.0;
            }
            nation.observe_day();
        }
        nation.close_year();

        let year = &nation.statistics;
        let worked = 3.0 * 365.0 - 100.0;
        assert!((year.unemployment_rate - 100.0 / (worked + 100.0)).abs() < 1e-12);
        assert!((year.employment_rate - worked / (3.0 * 365.0)).abs() < 1e-12);
        // 365 days paid 2 and 265 paid 1: each day counts, not each worker
        assert_eq!(year.median_wage, 2.0);
    }

    #[test]
    fn the_median_is_the_middle_value() {
        assert_eq!(median(vec![3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(vec![4.0, 1.0, 2.0, 3.0]), 2.5);
        assert_eq!(median(vec![]), 0.0);
    }

    #[test]
    fn ages_fall_into_their_groups() {
        assert_eq!(age_group(0), 0);
        assert_eq!(age_group(3), 1);
        assert_eq!(age_group(5), 2);
        assert_eq!(age_group(79), 16);
        assert_eq!(age_group(95), 17);
        assert_eq!(mother_group(14), None);
        assert_eq!(mother_group(15), Some(0));
        assert_eq!(mother_group(49), Some(6));
        assert_eq!(mother_group(50), None);
    }

    #[test]
    fn prices_move_by_last_years_spending_shares() {
        // Bread doubles, wood stays, beer was not bought last year: up by half
        let last = [1.0, 0.1, 0.0];
        let now = [2.0, 0.1, 0.5];
        let weights = [0.5, 0.5, 0.0];
        assert!((price_change(&last, &now, &weights) - 1.5).abs() < 1e-12);
    }

    #[test]
    fn with_a_steady_death_rate_life_expectancy_is_about_its_inverse() {
        // One death a year for 25 person-years in every group: a rate of 4 %
        let deaths = [1.0; AGE_GROUPS.len()];
        let age_days = [25.0 * DAYS_PER_YEAR as f64; AGE_GROUPS.len()];
        let expectancy = life_expectancy(&deaths, &age_days);
        assert!((expectancy - 25.0).abs() < 1.0, "{expectancy}");
    }

    #[test]
    fn with_no_deaths_the_last_age_group_takes_the_base_risk() {
        let deaths = [0.0; AGE_GROUPS.len()];
        let age_days = [MIN_EXPOSURE_YEARS * DAYS_PER_YEAR as f64; AGE_GROUPS.len()];
        let base = -(1.0 - yearly_death_chance(80)).ln();
        assert!((life_expectancy(&deaths, &age_days) - (80.0 + 1.0 / base)).abs() < 1e-9);
    }

    #[test]
    fn the_infant_death_chance_follows_the_death_rate_of_the_babies() {
        let mut deaths = [0.0; AGE_GROUPS.len()];
        let mut age_days = [0.0; AGE_GROUPS.len()];
        assert!(infant_death_chance(&deaths, &age_days).is_nan()); // no baby
        deaths[0] = 2.0;
        age_days[0] = 8.0 * DAYS_PER_YEAR as f64; // 8 baby-years, 2 deaths: 0.25 a year
        assert!((infant_death_chance(&deaths, &age_days) - 0.25 / 1.175).abs() < 1e-12);
        age_days[0] = 4.0 * DAYS_PER_YEAR as f64; // too few baby-years to tell
        assert!(infant_death_chance(&deaths, &age_days).is_nan());
    }

    #[test]
    fn demography_pools_the_last_ten_years() {
        let mut nation = two_singles();
        for year in 0..12 {
            nation.accounts.days = DAYS_PER_YEAR as f64;
            nation.accounts.person_days = 2.0 * DAYS_PER_YEAR as f64;
            nation.accounts.count_first_union(20.0 + year as f64);
            nation.close_year();
        }
        // The first two unions (at 20 and 21) are out of the window: 22 to 31
        assert_eq!(nation.past_years.len(), DEMOGRAPHY_YEARS);
        assert!((nation.statistics.union_age - 26.5).abs() < 1e-9);
    }

    #[test]
    fn fertility_adds_up_the_birth_rates_of_each_age() {
        // In each group, a birth a year for 5 women: 0.2 a year for 5 years, 7 groups
        let births = [1.0; MOTHER_GROUPS];
        let mut women = [5.0 * DAYS_PER_YEAR as f64; MOTHER_GROUPS];
        assert!((fertility(&births, &women) - 7.0).abs() < 1e-9);

        // A birth in a group where women lived a few days does not make 300 children
        women[6] = 18.0;
        assert!((fertility(&births, &women) - 6.0).abs() < 1e-9);
    }
}
