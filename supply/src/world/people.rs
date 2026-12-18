//! Citizens: birth, food, couples and death. Everything here is biology or
//! personal behaviour, not law.

use rand::{Rng, rngs::StdRng, seq::SliceRandom};

use super::economy::{BEER, BankAccount, CHARCUTERIE};
use super::genome::{GeneRng, Genome, Trait};
use crate::calendar::{DAYS_PER_YEAR, Day};

// Demography settings
pub const ADULT_AGE: u32 = 18; // can work, pays for own food, can form a couple
pub const PREGNANCY_DAYS: Day = 270;
pub const BREASTFEEDING_DAYS: Day = 365; // no new pregnancy during this time (tunable)
pub const COUPLE_CHANCE_PER_DAY: f64 = 1.0 / 730.0; // lower = later couples = fewer children (tunable)
pub const MAX_AGE_GAP: u32 = 10; // max age difference inside a couple
pub const FOOD_RESERVE_DAYS: f64 = 3.0; // bread at hand: a fed citizen has 3 days before the body starts to starve (tunable)
pub const BREAD_FOOD_DAYS: f64 = 1.2; // a bread feeds a bit more than a day: eating daily rebuilds the reserve
pub const HUNGRY_BELOW: f64 = 2.0; // reserve under this (2 days missed): pays any price

// Starvation. Once the bread at hand is gone, the body lives on its own reserve: the days
// of food missing add up, half rations included (a bread every other day misses 0.4 of a
// day each day), and a bread a day gives back 0.2. The stages below come with them, for an
// adult; a child or an old citizen, whose body holds less, gets there sooner (see
// `body_reserve_days`). Rough guesses: hunger strikers died after 46 to 73 days.
pub const BODY_RESERVE_DAYS: f64 = 30.0; // an adult dies after 30 days of food missing
pub const THIN_AFTER: f64 = 3.0; // days of food missing: a woman no longer conceives
pub const WEAK_AFTER: f64 = 7.0; // the risk of dying doubles
pub const EXHAUSTED_AFTER: f64 = 14.0; // ten times the risk, and too weak to work
pub const WEAK_DEATH_FACTOR: f64 = 2.0;
pub const EXHAUSTED_DEATH_FACTOR: f64 = 10.0;

// Heating settings
pub const WOOD_PER_HOUSEHOLD: f64 = 15.0; // kg of firewood a household burns on a winter day (about 5 stères a winter)
pub const COLD_DEATH_FACTOR: f64 = 5.0; // a day without heating multiplies the risk of dying that day (an assumption)

// Character settings: how the Spending and Work traits shape behaviour (see genome.rs)
// The most a citizen pays for a bread, as a share of the day's means of their household:
// all of them at 0 on Spending, half for the stingiest, one and a half for the biggest spender
pub const BREAD_SHARE_AVERAGE: f64 = 1.0;
pub const BREAD_SHARE_PER_SPENDING: f64 = 0.5;
pub const MEANS_SAVINGS_DAYS: f64 = 30.0; // the means of a day count a month's share of the savings
// The lowest wage accepted is a factor times what the household lacks without this job,
// and at least a bread: 1.5 at 0 on Spending and Work
pub const ACCEPTED_WAGE_FACTOR: f64 = 1.5;
pub const ACCEPTED_WAGE_PER_SPENDING: f64 = 0.5; // a big spender (+1) asks for twice what is lacking
pub const ACCEPTED_WAGE_PER_WORK: f64 = 0.5; // a hard worker (+1) settles for what is lacking
pub const NEED_SAVINGS_BREADS: f64 = 10.0; // under these savings a citizen is in need
pub const INCOME_DAYS: f64 = 30.0; // what comes in besides wages is averaged over about a month

// Savings a citizen keeps safe: never put into a company. Each partner needs them to set
// up a home with the other.
pub const SAVINGS_CUSHION_BREADS: f64 = 30.0;

// The reserve: the savings a citizen keeps before treating themselves (see
// `Citizen::reserve`). The cushion, and for each child not yet settled half of the cushion
// it will need to set up home: each parent puts aside half of its dowry. Foresight
// multiplies it by 3 to the power of the trait: a third for the improvident (-1), three
// times as much for the provident (+1).
pub const DOWRY_PER_CHILD_BREADS: f64 = 15.0;
pub const RESERVE_PER_FORESIGHT: f64 = 3.0;

// Outings: how much an adult spends on their pleasures. The daily budget is a share of
// the savings above the reserve: 2.5 % × (Spending + 0.4), so nothing for the stingy
// (-0.4 or less), 1 % at 0, 2 % at +0.4 and 3.5 % at +1.
pub const OUTING_SHARE_PER_SPENDING: f64 = 0.025;
pub const OUTING_SPENDING_OFFSET: f64 = 0.4;
// Tastes: each citizen ranks the pleasures at birth and follows the ranking, except on a
// whim, one evening in ten, when any order goes
pub const WHIM_CHANCE: f64 = 0.1;
// What a citizen drinks at the inn in an evening, in litres: at least a demi of 25 cl
// (a budget that does not pay it stays home), at most four
pub const MIN_BEER_PER_EVENING: f64 = 0.25;
pub const MAX_BEER_PER_EVENING: f64 = 1.0;
// A litre of beer, about 400 kcal, feeds 0.4 of a day: the inn brews it from a quarter
// of a kilo of wheat
pub const BEER_FOOD_DAYS: f64 = 0.4;
// What a citizen eats of charcuterie in an evening, in kilos: 50 to 200 g. A kilo, about
// 4 000 kcal (dry sausage), feeds 4 days, as a bread of a third of a kilo of flour, about
// 1 200 kcal, feeds 1.2 (`BREAD_FOOD_DAYS`).
pub const MIN_CHARCUTERIE_PER_EVENING: f64 = 0.05;
pub const MAX_CHARCUTERIE_PER_EVENING: f64 = 0.2;
pub const CHARCUTERIE_FOOD_DAYS: f64 = 4.0;

/// Something an adult can treat themselves to in the evening: the least and the most of
/// it in an evening, and the days of food a unit gives.
pub struct Pleasure {
    pub item: u32,
    pub least: f64,
    pub most: f64,
    pub food_days: f64,
}

/// The pleasures of an evening out: beer at the inn, charcuterie.
pub const PLEASURES: [Pleasure; 2] = [
    Pleasure {
        item: BEER,
        least: MIN_BEER_PER_EVENING,
        most: MAX_BEER_PER_EVENING,
        food_days: BEER_FOOD_DAYS,
    },
    Pleasure {
        item: CHARCUTERIE,
        least: MIN_CHARCUTERIE_PER_EVENING,
        most: MAX_CHARCUTERIE_PER_EVENING,
        food_days: CHARCUTERIE_FOOD_DAYS,
    },
];

// Happiness settings: the daily score and how happiness follows it
pub const HAPPINESS_DAYS: f64 = 30.0; // happiness follows the daily score over about a month
pub const HUNGRY_SCORE: f64 = -2.0;
pub const FED_SCORE: f64 = 1.0; // ate a bread today, and is not hungry
pub const COLD_SCORE: f64 = -1.0;
pub const CHILD_SCORE_PER_FAMILY: f64 = 0.5; // a living child counts half as much as a partner
pub const REASSURING_SAVINGS_BREADS: f64 = 30.0; // these savings fully reassure a stingy citizen
pub const GRIEF_PARTNER_OR_CHILD: f64 = 2.0; // grief at the death of a partner or a child
pub const GRIEF_PARENT: f64 = 1.0; // grief at the death of a parent
pub const GRIEF_KEPT_PER_DAY: f64 = 0.99; // grief fades by half in about 69 days

/// How far hunger has gone (see the starvation settings). The stages come in this
/// order: each one is worse than the one before.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Hunger {
    /// Bread at hand for two days or more
    Fed,
    /// The bread at hand runs low, or a few days of food are missing: pays any price
    Hungry,
    /// 3 days of food missing: a woman no longer conceives
    Thin,
    /// 7 days: the risk of dying doubles
    Weak,
    /// 14 days: ten times the risk, and too weak to work
    Exhausted,
    /// 30 days: the body's reserve is used up, and the citizen dies
    Starved,
}

#[derive(Debug, PartialEq)]
pub enum Gender {
    Female,
    Male,
}

impl Gender {
    /// About 105 boys are born for 100 girls.
    pub fn random(rng: &mut StdRng) -> Gender {
        if rng.random_bool(105.0 / 205.0) {
            Gender::Male
        } else {
            Gender::Female
        }
    }

    #[allow(dead_code)] // handy for debug prints
    pub fn short(&self) -> &str {
        match self {
            Gender::Female => "F",
            Gender::Male => "M",
        }
    }
}

/// A pregnancy in progress: who the father is, when the baby is due, and the baby's
/// genome, drawn at conception (the father may die before the birth).
#[derive(Debug, Clone, Copy)]
pub struct Pregnancy {
    pub father_id: u32,
    pub due_day: Day,
    pub child_genome: Genome,
}

#[derive(Debug)]
pub struct Citizen {
    pub id: u32,
    /// Day of birth (negative for citizens born before the simulation started)
    pub birth_day: Day,
    pub gender: Gender,
    pub bank_account: BankAccount,
    pub mother_id: Option<u32>,
    pub father_id: Option<u32>,
    pub partner_id: Option<u32>,
    pub pregnancy: Option<Pregnancy>,
    /// A mother cannot get pregnant again before this day (breastfeeding)
    pub fertile_from_day: Day,
    /// Days of bread at hand, 3 at most. Below 0, the days of food missing: the body
    /// lives on its own reserve (see `Hunger`).
    pub food_reserve: f64,
    /// Index of the company the citizen works for
    pub employer: Option<usize>,
    /// Day the citizen was hired, and the wage of the contract they signed that day
    /// (both meaningful only with an employer). The company never lowers it; the worker
    /// may ask for a raise (see `raise_wanted`). An owner who works in their company has
    /// no contract: they pay themselves the wage it offers.
    pub hired_day: Day,
    pub contract_wage: f64,
    /// Wage received today (0 without a job)
    pub wage_today: f64,
    /// True if the citizen's household could not heat their home today (winter only)
    pub cold: bool,
    /// Inherited at conception, never changes (see genome.rs). The laws do not see it.
    pub genome: Genome,
    /// True if the citizen ate a day's food today: a bread, or less bread after an evening
    /// of charcuterie
    pub ate_today: bool,
    /// Days of food eaten last evening (charcuterie): it counts in the next day's food,
    /// and the citizen buys only the part of a bread that is still missing
    pub evening_food: f64,
    /// True if the citizen treated themselves to a pleasure this evening
    pub went_out: bool,
    /// How well life goes, smoothed over about a month around the level of the Mood trait
    pub happiness: f64,
    /// Grief for a close relative who died. It fades a little every day.
    pub grief: f64,
    /// Disposable income received since the 1st of January: wages, the owner's share,
    /// law payments received less law payments made (see accounts.rs)
    pub income: f64,
    /// What comes in a day besides wages, averaged over about a month: the owner's share
    /// and the law payments received (taxes paid are not taken off). The household counts
    /// it to know what it lacks (see `lowest_wage_accepted`).
    pub other_income: f64,
    /// True once the citizen has formed a couple: a later one is not a first union
    pub partnered_before: bool,
    /// The pleasures (indices in `PLEASURES`), the favourite first: drawn at birth, not
    /// inherited
    pub tastes: [usize; PLEASURES.len()],
}

impl Citizen {
    /// A citizen with an average genome: the nation gives the real one (see `Nation`).
    pub fn new(id: u32, birth_day: Day, gender: Gender) -> Citizen {
        Citizen {
            id,
            birth_day,
            gender,
            bank_account: BankAccount::new(),
            mother_id: None,
            father_id: None,
            partner_id: None,
            pregnancy: None,
            fertile_from_day: 0,
            food_reserve: FOOD_RESERVE_DAYS,
            employer: None,
            hired_day: 0,
            contract_wage: 0.0,
            wage_today: 0.0,
            cold: false,
            genome: Genome::default(),
            ate_today: false,
            evening_food: 0.0,
            went_out: false,
            happiness: 0.0,
            grief: 0.0,
            income: 0.0,
            other_income: 0.0,
            partnered_before: false,
            tastes: std::array::from_fn(|p| p),
        }
    }

    /// Above this price the citizen does not buy bread, unless hungry: a share of `means`,
    /// what their household has a day per member (see `Nation::daily_means`). Bread is the
    /// necessary: an average citizen puts all of it into a bread if need be, the stingiest
    /// half, the biggest spender one and a half. This makes the demand curve: the dearer
    /// the bread, the fewer buyers. It follows what the citizens have, not a sum of money.
    pub fn max_bread_price(&self, means: f64) -> f64 {
        let spending = self.genome.trait_value(Trait::Spending);
        (BREAD_SHARE_AVERAGE + BREAD_SHARE_PER_SPENDING * spending) * means
    }

    /// The lowest wage the citizen accepts for a job: a factor times what their household
    /// lacks a day without this job (see `Nation::household_shortfalls`), and at least
    /// times a bread. The factor is 1.5 at 0 on Spending and Work: a big spender asks for
    /// more, a hard worker settles for less. Nobody works for less than the price of a
    /// bread, and a citizen in need takes any job that pays that.
    pub fn lowest_wage_accepted(&self, bread_price: f64, household_lacks: f64) -> f64 {
        if self.is_in_need(bread_price) {
            return bread_price;
        }
        let spending = self.genome.trait_value(Trait::Spending);
        let work = self.genome.trait_value(Trait::Work);
        let factor = ACCEPTED_WAGE_FACTOR + ACCEPTED_WAGE_PER_SPENDING * spending
            - ACCEPTED_WAGE_PER_WORK * work;
        (factor * household_lacks.max(bread_price)).max(bread_price)
    }

    /// The raise an employee asks for, if any. On a morning when what comes into their
    /// household, their pay included, no longer covers its needs, or when their pay no
    /// longer buys a bread, they ask for what they would ask for a new job (see
    /// `lowest_wage_accepted`). `pay` is what they were paid yesterday, `household_lacks`
    /// what their household lacks a day with it. As they ask for more than what is
    /// lacking, a small rise in the price of bread does not make them ask again. A citizen
    /// in need asks at most for a bread: they would take any job paid that.
    pub fn raise_wanted(&self, bread_price: f64, pay: f64, household_lacks: f64) -> Option<f64> {
        if household_lacks <= 0.0 && pay >= bread_price {
            return None;
        }
        let wanted = self.lowest_wage_accepted(bread_price, household_lacks + pay);
        (wanted > pay).then_some(wanted)
    }

    /// Money other than a wage comes in: it counts in the average of the last month.
    pub fn receive_other_income(&mut self, amount: f64) {
        self.other_income += amount / INCOME_DAYS;
    }

    /// A new day: the average of what came in besides wages forgets a thirtieth of itself.
    pub fn age_other_income(&mut self) {
        self.other_income *= 1.0 - 1.0 / INCOME_DAYS;
    }

    /// A lazy citizen (-0.4 or less on Work) looks for work only when in need. Everybody
    /// else always looks.
    pub fn looks_for_work(&self, bread_price: f64) -> bool {
        !self.genome.is_low(Trait::Work) || self.is_in_need(bread_price)
    }

    /// An adult without a job who looks for one: the job seekers a State can count.
    /// A citizen exhausted by hunger cannot work, and does not look.
    pub fn is_seeking_work(&self, today: Day, bread_price: f64) -> bool {
        self.is_adult(today)
            && self.employer.is_none()
            && self.can_work(today)
            && self.looks_for_work(bread_price)
    }

    /// The savings the citizen wants to keep before treating themselves: their cushion,
    /// and for each of their `children` not yet settled half of its dowry. A third of it
    /// for the improvident (-1 on Foresight), three times as much for the provident (+1).
    pub fn reserve(&self, bread_price: f64, children: usize) -> f64 {
        let foresight = self.genome.trait_value(Trait::Foresight);
        let breads = SAVINGS_CUSHION_BREADS + DOWRY_PER_CHILD_BREADS * children as f64;
        RESERVE_PER_FORESIGHT.powf(foresight) * breads * bread_price
    }

    /// What the citizen spends on their pleasures tonight: a share of the savings above
    /// their reserve. The share grows with Spending: nothing for the stingy (-0.4 or
    /// less), 1 % a day at 0, 3.5 % at +1. A big spender does not count: they dip into
    /// their reserve, the more so the higher they are on Spending (all of it at +1).
    pub fn outing_budget(&self, bread_price: f64, children: usize) -> f64 {
        let spending = self.genome.trait_value(Trait::Spending);
        let share = (OUTING_SHARE_PER_SPENDING * (spending + OUTING_SPENDING_OFFSET)).max(0.0);
        let kept = self.reserve(bread_price, children) * (1.0 - spending.max(0.0));
        share * (self.bank_account.balance - kept).max(0.0)
    }

    /// What the citizen gives a child who sets up home: the child's share of what they
    /// put aside for their `children` not yet settled, this one included. That is the
    /// savings above their own reserve, up to the half dowries in it.
    pub fn dowry(&self, bread_price: f64, children: usize) -> f64 {
        if children == 0 {
            return 0.0;
        }
        let own = self.reserve(bread_price, 0);
        let put_aside = self.reserve(bread_price, children) - own;
        (self.bank_account.balance - own).clamp(0.0, put_aside) / children as f64
    }

    /// The pleasures in the order the citizen wants them tonight: their tastes, except on
    /// a whim (`WHIM_CHANCE`), when any order goes.
    pub fn evening_wishes(&self, rng: &mut StdRng) -> [usize; PLEASURES.len()] {
        let mut wishes = self.tastes;
        if rng.random_bool(WHIM_CHANCE) {
            wishes.shuffle(rng);
        }
        wishes
    }

    /// The level happiness returns to when nothing happens: the Mood trait, from -1 to +1.
    pub fn base_happiness(&self) -> f64 {
        self.genome.trait_value(Trait::Mood)
    }

    /// How today went, for this citizen and their genes: food and warmth for everyone;
    /// for an adult, a job and a family that suit their Work and Family traits, and an
    /// evening at the inn for a spender; savings that reassure the stingy; less the grief
    /// for a relative who died.
    pub fn daily_score(&self, today: Day, bread_price: f64, has_child: bool) -> f64 {
        let mut score = if self.is_hungry() {
            HUNGRY_SCORE
        } else if self.ate_today {
            FED_SCORE
        } else {
            0.0
        };
        if self.cold {
            score += COLD_SCORE;
        }
        if self.is_adult(today) {
            // A situation that suits the trait makes a good day, the other one a bad day
            let work = self.genome.trait_value(Trait::Work);
            score += if self.employer.is_some() { work } else { -work };
            let family = self.genome.trait_value(Trait::Family);
            score += if self.partner_id.is_some() {
                family
            } else {
                -family
            };
            if has_child {
                score += CHILD_SCORE_PER_FAMILY * family;
            }
            let spending = self.genome.trait_value(Trait::Spending);
            if spending > 0.0 {
                score += if self.went_out { spending } else { -spending };
            }
        }
        let spending = self.genome.trait_value(Trait::Spending);
        if spending < 0.0 && bread_price > 0.0 {
            let reassurance = self.bank_account.balance / (REASSURING_SAVINGS_BREADS * bread_price);
            score += -spending * reassurance.clamp(0.0, 1.0);
        }
        score - self.grief
    }

    /// Happiness moves a thirtieth of the way towards the Mood level plus today's score.
    /// Grief fades a little.
    pub fn update_happiness(&mut self, score: f64) {
        let target = self.base_happiness() + score;
        self.happiness += (target - self.happiness) / HAPPINESS_DAYS;
        self.grief *= GRIEF_KEPT_PER_DAY;
    }

    /// In need: hungry, or with savings under 10 breads.
    pub fn is_in_need(&self, bread_price: f64) -> bool {
        self.is_hungry() || self.bank_account.balance < NEED_SAVINGS_BREADS * bread_price
    }

    /// Chance of dying today of age or illness. A day without heating multiplies it, and
    /// so does a body weakened by hunger: babies and the old, already the most at risk,
    /// are the ones the cold and hunger kill most.
    pub fn death_chance_today(&self, today: Day) -> f64 {
        let mut chance = daily_chance(yearly_death_chance(self.age(today)));
        if self.cold {
            chance *= COLD_DEATH_FACTOR;
        }
        match self.hunger(today) {
            Hunger::Weak => chance *= WEAK_DEATH_FACTOR,
            Hunger::Exhausted => chance *= EXHAUSTED_DEATH_FACTOR,
            _ => {}
        }
        chance.min(1.0)
    }

    /// Age in full years.
    pub fn age(&self, today: Day) -> u32 {
        ((today - self.birth_day) / DAYS_PER_YEAR) as u32
    }

    pub fn is_adult(&self, today: Day) -> bool {
        self.age(today) >= ADULT_AGE
    }

    pub fn is_hungry(&self) -> bool {
        self.food_reserve < HUNGRY_BELOW
    }

    /// How far hunger has gone today. Past the bread at hand, the stages come with the
    /// days of food missing, counted as for an adult: the body of a child or of an old
    /// citizen holds less, and gets there sooner.
    pub fn hunger(&self, today: Day) -> Hunger {
        let missing = (-self.food_reserve).max(0.0);
        let as_adult = missing * BODY_RESERVE_DAYS / body_reserve_days(self.age(today));
        if as_adult >= BODY_RESERVE_DAYS {
            Hunger::Starved
        } else if as_adult > EXHAUSTED_AFTER {
            Hunger::Exhausted
        } else if as_adult > WEAK_AFTER {
            Hunger::Weak
        } else if as_adult > THIN_AFTER {
            Hunger::Thin
        } else if self.is_hungry() {
            Hunger::Hungry
        } else {
            Hunger::Fed
        }
    }

    /// Exhausted by hunger, a citizen is too weak to work.
    pub fn can_work(&self, today: Day) -> bool {
        self.hunger(today) < Hunger::Exhausted
    }

    /// The part of a bread the citizen buys today: a whole one, or what is still missing
    /// after last evening's charcuterie.
    pub fn bread_wanted(&self) -> f64 {
        (1.0 - self.evening_food / BREAD_FOOD_DAYS).max(0.0)
    }

    /// Each day uses one day of food reserve. A bread gives a bit more than one day,
    /// so eating every day slowly rebuilds the reserve, and half rations slowly empty it.
    /// `bread` is what the citizen ate of a bread today; last evening's food counts too.
    pub fn live_one_day(&mut self, bread: f64) {
        let food = bread * BREAD_FOOD_DAYS + self.evening_food;
        self.evening_food = 0.0;
        self.ate_today = food >= BREAD_FOOD_DAYS - 1e-9;
        self.food_reserve -= 1.0;
        if food > 0.0 {
            self.food_reserve = (self.food_reserve + food).min(FOOD_RESERVE_DAYS);
        }
    }
}

/// Days of food missing that the body survives, by age: 30 for an adult. A young child
/// holds a third of that, an older child and an old citizen two thirds. Rough guesses.
pub fn body_reserve_days(age: u32) -> f64 {
    match age {
        0..=4 => BODY_RESERVE_DAYS / 3.0,
        5..=14 => BODY_RESERVE_DAYS * 2.0 / 3.0,
        15..=59 => BODY_RESERVE_DAYS,
        _ => BODY_RESERVE_DAYS * 2.0 / 3.0,
    }
}

/// Births per year for a woman in a couple, by her age.
/// From 20 to 49: Coale-Trussell natural fertility (populations without contraception).
/// 16-19 is not in their table: this is our own lower guess.
pub fn yearly_birth_rate(mother_age: u32) -> f64 {
    match mother_age {
        16..=19 => 0.30,
        20..=24 => 0.460,
        25..=29 => 0.431,
        30..=34 => 0.395,
        35..=39 => 0.322,
        40..=44 => 0.167,
        45..=49 => 0.024,
        _ => 0.0,
    }
}

/// Daily chance to conceive for a woman who is neither pregnant nor breastfeeding.
/// Pregnancy and breastfeeding take time, so the chance is raised to keep
/// the yearly birth rate of the table on average.
pub fn daily_conception_chance(mother_age: u32) -> f64 {
    let rate = yearly_birth_rate(mother_age);
    if rate == 0.0 {
        return 0.0;
    }
    let days_between_births = DAYS_PER_YEAR as f64 / rate;
    let days_waiting = days_between_births - (PREGNANCY_DAYS + BREASTFEEDING_DAYS) as f64;
    1.0 / days_waiting
}

/// Rough pre-industrial chance of dying within a year, by age.
/// Tuned so that about 27 % die before 1 and half before 11 (France, around 1750).
/// Adult values are rough guesses: the risk roughly doubles every 10 years.
pub fn yearly_death_chance(age: u32) -> f64 {
    match age {
        0 => 0.27,
        1..=4 => 0.065,
        5..=9 => 0.015,
        10..=19 => 0.007,
        20..=39 => 0.012,
        40..=49 => 0.017,
        50..=59 => 0.03,
        60..=69 => 0.06,
        70..=79 => 0.12,
        _ => 0.25,
    }
}

/// Converts a yearly chance into a daily one (same total over a whole year).
pub fn daily_chance(yearly: f64) -> f64 {
    1.0 - (1.0 - yearly).powf(1.0 / DAYS_PER_YEAR as f64)
}

/// True for a parent and their child, or for (half-)siblings.
pub fn are_related(a: &Citizen, b: &Citizen) -> bool {
    let same_mother = a.mother_id.is_some() && a.mother_id == b.mother_id;
    let same_father = a.father_id.is_some() && a.father_id == b.father_id;
    let parent_and_child = a.mother_id == Some(b.id)
        || a.father_id == Some(b.id)
        || b.mother_id == Some(a.id)
        || b.father_id == Some(a.id);
    same_mother || same_father || parent_and_child
}

/// A newborn's tastes: the pleasures in a random order, the favourite first.
pub fn draw_tastes(rng: &mut GeneRng) -> [usize; PLEASURES.len()] {
    let mut tastes = std::array::from_fn(|p| p);
    rng.shuffle(&mut tastes);
    tastes
}

/// Can these two singles form a couple? Their ages are close, they are not related, and
/// each has their savings cushion (30 breads) to set up a home, counting the dowries
/// their parents would give them (`dowries`: the woman's, then the man's).
pub fn can_form_couple(
    woman: &Citizen,
    man: &Citizen,
    today: Day,
    bread_price: f64,
    dowries: [f64; 2],
) -> bool {
    let age_gap = woman.age(today).abs_diff(man.age(today));
    let cushion = SAVINGS_CUSHION_BREADS * bread_price;
    age_gap <= MAX_AGE_GAP
        && !are_related(woman, man)
        && woman.bank_account.balance + dowries[0] >= cushion
        && man.bank_account.balance + dowries[1] >= cushion
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;

    use super::*;

    #[test]
    fn cold_multiplies_the_risk_of_dying() {
        let mut baby = Citizen::new(1, 0, Gender::Female);
        let mut adult = Citizen::new(2, -30 * DAYS_PER_YEAR, Gender::Male);
        let warm_baby = baby.death_chance_today(10);
        let warm_adult = adult.death_chance_today(10);

        baby.cold = true;
        adult.cold = true;

        assert!((baby.death_chance_today(10) - warm_baby * COLD_DEATH_FACTOR).abs() < 1e-12);
        assert!((adult.death_chance_today(10) - warm_adult * COLD_DEATH_FACTOR).abs() < 1e-12);
        assert!(baby.death_chance_today(10) > 20.0 * adult.death_chance_today(10));
    }

    #[test]
    fn no_births_outside_fertile_ages() {
        assert_eq!(yearly_birth_rate(15), 0.0);
        assert_eq!(yearly_birth_rate(50), 0.0);
        assert_eq!(daily_conception_chance(50), 0.0);
    }

    #[test]
    fn conception_chance_compensates_pregnancy_and_breastfeeding() {
        // At 22: one birth every 365 / 0.46 = 793 days on average.
        // 270 days pregnant + 365 breastfeeding leave 158 days to conceive.
        let chance = daily_conception_chance(22);
        assert!((1.0 / chance - (365.0 / 0.46 - 635.0)).abs() < 1e-9);
    }

    #[test]
    fn daily_chance_adds_up_to_the_yearly_chance() {
        let daily = daily_chance(0.27);
        let survive_one_year = (1.0 - daily).powi(365);
        assert!((1.0 - survive_one_year - 0.27).abs() < 1e-9);
    }

    #[test]
    fn age_is_counted_in_full_years() {
        let citizen = Citizen::new(1, -25 * DAYS_PER_YEAR, Gender::Female);

        assert_eq!(citizen.age(0), 25);
        assert_eq!(citizen.age(DAYS_PER_YEAR - 1), 25);
        assert_eq!(citizen.age(DAYS_PER_YEAR), 26);
    }

    #[test]
    fn eating_every_day_keeps_the_reserve_full() {
        let mut citizen = Citizen::new(1, 0, Gender::Female);
        for _ in 0..100 {
            citizen.live_one_day(1.0);
        }
        assert_eq!(citizen.food_reserve, FOOD_RESERVE_DAYS);
    }

    #[test]
    fn eating_every_other_day_slowly_empties_the_reserve() {
        let mut citizen = Citizen::new(1, 0, Gender::Female);
        for day in 0..4 {
            citizen.live_one_day(f64::from(day % 2));
        }
        // 4 days used, 2 breads eaten: 3 - 4 + 2.4 = 1.4
        let expected = FOOD_RESERVE_DAYS - 4.0 + 2.0 * BREAD_FOOD_DAYS;
        assert!((citizen.food_reserve - expected).abs() < 1e-9);
        assert!(citizen.is_hungry());
    }

    /// An adult aged 30 who has gone without bread for so many days.
    fn adult_without_bread(days: u32) -> Citizen {
        let mut citizen = Citizen::new(1, -30 * DAYS_PER_YEAR, Gender::Female);
        for _ in 0..days {
            citizen.live_one_day(0.0);
        }
        citizen
    }

    #[test]
    fn an_adult_without_bread_goes_through_the_stages_of_hunger_and_dies_after_a_month() {
        // 3 days of bread at hand, then the body's reserve of 30 days
        let stage = |days| adult_without_bread(days).hunger(0);
        assert_eq!(stage(0), Hunger::Fed);
        assert_eq!(stage(2), Hunger::Hungry); // 1 day of bread left: pays any price
        assert_eq!(stage(3 + 3), Hunger::Hungry); // 3 days of food missing
        assert_eq!(stage(3 + 4), Hunger::Thin);
        assert_eq!(stage(3 + 8), Hunger::Weak);
        assert_eq!(stage(3 + 15), Hunger::Exhausted);
        assert_eq!(stage(3 + 29), Hunger::Exhausted);
        assert_eq!(stage(3 + 30), Hunger::Starved);
    }

    #[test]
    fn a_bread_a_day_slowly_makes_up_for_the_days_of_food_missing() {
        let mut citizen = adult_without_bread(3 + 8); // weak
        for _ in 0..6 {
            citizen.live_one_day(1.0); // 0.2 of a day back each day
        }
        assert!((citizen.food_reserve + 6.8).abs() < 1e-9);
        assert_eq!(citizen.hunger(0), Hunger::Thin);
    }

    #[test]
    fn a_child_or_an_old_citizen_starves_sooner_than_an_adult() {
        assert_eq!(body_reserve_days(2), 10.0);
        assert_eq!(body_reserve_days(10), 20.0);
        assert_eq!(body_reserve_days(30), 30.0);
        assert_eq!(body_reserve_days(70), 20.0);

        // 10 days of food missing: a toddler dies, an old citizen is exhausted, an adult
        // only weak
        let missing_ten_days = |age: Day| {
            let mut citizen = Citizen::new(1, -age * DAYS_PER_YEAR, Gender::Male);
            citizen.food_reserve = -10.0;
            citizen.hunger(0)
        };
        assert_eq!(missing_ten_days(2), Hunger::Starved);
        assert_eq!(missing_ten_days(70), Hunger::Exhausted);
        assert_eq!(missing_ten_days(30), Hunger::Weak);
    }

    #[test]
    fn a_body_weakened_by_hunger_runs_a_higher_risk_of_dying_and_cannot_work() {
        let fed = adult_without_bread(0);
        let weak = adult_without_bread(3 + 8);
        let exhausted = adult_without_bread(3 + 15);
        let risk = fed.death_chance_today(0);

        assert!((weak.death_chance_today(0) - risk * WEAK_DEATH_FACTOR).abs() < 1e-12);
        assert!((exhausted.death_chance_today(0) - risk * EXHAUSTED_DEATH_FACTOR).abs() < 1e-12);
        assert!(weak.can_work(0));
        assert!(!exhausted.can_work(0));
        assert!(!exhausted.is_seeking_work(0, 1.0));
    }

    #[test]
    fn siblings_and_parents_are_related() {
        let mother = Citizen::new(1, -30 * DAYS_PER_YEAR, Gender::Female);
        let father = Citizen::new(2, -30 * DAYS_PER_YEAR, Gender::Male);
        let mut child_1 = Citizen::new(3, 0, Gender::Male);
        let mut child_2 = Citizen::new(4, 0, Gender::Female);
        let stranger = Citizen::new(5, 0, Gender::Male);
        for child in [&mut child_1, &mut child_2] {
            child.mother_id = Some(1);
            child.father_id = Some(2);
        }

        assert!(are_related(&child_1, &child_2)); // siblings
        assert!(are_related(&mother, &child_1)); // mother and child
        assert!(are_related(&child_2, &father)); // child and father
        assert!(!are_related(&child_1, &stranger));
        assert!(!are_related(&mother, &father)); // the couple
    }

    #[test]
    fn a_couple_needs_a_small_age_gap_and_each_their_savings_cushion_dowry_included() {
        let mut woman = Citizen::new(1, -20 * DAYS_PER_YEAR, Gender::Female); // 100 in savings
        let mut man = Citizen::new(2, -25 * DAYS_PER_YEAR, Gender::Male);
        let old_man = Citizen::new(3, -40 * DAYS_PER_YEAR, Gender::Male);
        let no_dowry = [0.0, 0.0];
        assert!(can_form_couple(&woman, &man, 0, 1.0, no_dowry));
        assert!(!can_form_couple(&woman, &old_man, 0, 1.0, no_dowry));

        man.bank_account.balance = 30.0; // just his cushion, at a bread of 1.0
        assert!(can_form_couple(&woman, &man, 0, 1.0, no_dowry));
        assert!(!can_form_couple(&woman, &man, 0, 1.1, no_dowry)); // bread dearer: not enough

        woman.bank_account.balance = 29.0; // she lacks a bread
        assert!(!can_form_couple(&woman, &man, 0, 1.0, no_dowry));
        assert!(can_form_couple(&woman, &man, 0, 1.0, [1.0, 0.0])); // her parents give it
    }

    #[test]
    fn a_citizen_pays_for_bread_up_to_a_share_of_their_means_bigger_for_a_spender() {
        let mut citizen = Citizen::new(1, 0, Gender::Female);
        assert_eq!(citizen.max_bread_price(2.0), 2.0); // an average genome: all of it
        assert_eq!(citizen.max_bread_price(4.0), 4.0); // twice the means, twice the price

        citizen.genome = Genome::default().with_trait(Trait::Spending, true);
        assert_eq!(citizen.max_bread_price(2.0), 3.0); // one and a half

        citizen.genome = Genome::default().with_trait(Trait::Spending, false);
        assert_eq!(citizen.max_bread_price(2.0), 1.0); // half
    }

    #[test]
    fn a_spender_asks_for_a_higher_wage_and_a_hard_worker_for_a_lower_one() {
        // A household that lacks nothing: the factor applies to a bread
        let mut citizen = Citizen::new(1, 0, Gender::Female);
        assert_eq!(citizen.lowest_wage_accepted(2.0, 0.0), 3.0); // 1.5 breads at 2.0 each

        citizen.genome = Genome::default()
            .with_trait(Trait::Spending, true)
            .with_trait(Trait::Work, false);
        assert_eq!(citizen.lowest_wage_accepted(2.0, 0.0), 5.0); // 2.5 breads

        citizen.genome = Genome::default().with_trait(Trait::Work, true);
        assert_eq!(citizen.lowest_wage_accepted(2.0, 0.0), 2.0); // 1 bread

        citizen.genome = Genome::default()
            .with_trait(Trait::Spending, false)
            .with_trait(Trait::Work, true);
        assert_eq!(citizen.lowest_wage_accepted(2.0, 0.0), 2.0); // 0.5 bread, raised to 1
    }

    #[test]
    fn a_citizen_asks_for_a_factor_of_what_their_household_lacks() {
        let mut citizen = Citizen::new(1, 0, Gender::Female);
        assert_eq!(citizen.lowest_wage_accepted(2.0, 6.0), 9.0); // 1.5 × 3 breads
        assert_eq!(citizen.lowest_wage_accepted(2.0, 1.0), 3.0); // at least 1.5 × a bread

        citizen.genome = Genome::default().with_trait(Trait::Work, true);
        assert_eq!(citizen.lowest_wage_accepted(2.0, 6.0), 6.0); // 1 × 3 breads

        citizen.genome = Genome::default()
            .with_trait(Trait::Spending, false)
            .with_trait(Trait::Work, true);
        assert_eq!(citizen.lowest_wage_accepted(2.0, 6.0), 3.0); // 0.5 × 3 breads
    }

    #[test]
    fn what_comes_in_besides_wages_is_averaged_over_about_a_month() {
        let mut citizen = Citizen::new(1, 0, Gender::Female);
        for _ in 0..1000 {
            citizen.age_other_income();
            citizen.receive_other_income(2.0); // 2.0 every day
        }
        assert!((citizen.other_income - 2.0).abs() < 1e-6);

        for _ in 0..30 {
            citizen.age_other_income(); // a month with nothing
        }
        assert!((citizen.other_income - 2.0 * (29.0_f64 / 30.0).powi(30)).abs() < 1e-9);
        assert!(citizen.other_income < 0.8);
    }

    #[test]
    fn a_citizen_in_need_takes_any_job_that_pays_a_bread() {
        let mut spender = Citizen::new(1, 0, Gender::Female); // 100 in savings
        spender.genome = Genome::default().with_trait(Trait::Spending, true);
        assert_eq!(spender.lowest_wage_accepted(1.0, 3.0), 6.0); // her household lacks 3 breads

        spender.bank_account.balance = 9.0; // under 10 breads
        assert_eq!(spender.lowest_wage_accepted(1.0, 3.0), 1.0);

        spender.bank_account.balance = 100.0;
        spender.food_reserve = 1.0; // hungry
        assert_eq!(spender.lowest_wage_accepted(1.0, 3.0), 1.0);
    }

    #[test]
    fn an_employee_asks_for_a_raise_only_when_their_household_no_longer_makes_ends_meet() {
        let mut worker = Citizen::new(1, 0, Gender::Female); // 100 in savings
        // Paid 4, her household gets 1 more than it needs: she asks for nothing
        assert_eq!(worker.raise_wanted(1.0, 4.0, -1.0), None);
        // A child is born, and her household lacks 1: without her pay it would lack 5,
        // and she asks what she would ask for a new job, 1.5 × 5
        assert_eq!(worker.raise_wanted(1.0, 4.0, 1.0), Some(7.5));
        // Her pay no longer buys a bread: she asks for 1.5 breads
        assert_eq!(worker.raise_wanted(5.0, 4.0, -1.0), Some(7.5));

        // A hard worker who spends little settles for 0.5 × 5: no raise
        worker.genome = Genome::default()
            .with_trait(Trait::Spending, false)
            .with_trait(Trait::Work, true);
        assert_eq!(worker.raise_wanted(1.0, 4.0, 1.0), None);

        // In need, she would take any job paid a bread: she keeps hers
        worker.genome = Genome::default();
        worker.bank_account.balance = 9.0;
        assert_eq!(worker.raise_wanted(1.0, 4.0, 1.0), None);
        assert_eq!(worker.raise_wanted(1.0, 0.5, 1.0), Some(1.0));
    }

    #[test]
    fn a_lazy_citizen_looks_for_work_only_when_in_need() {
        let mut lazy = Citizen::new(1, 0, Gender::Female);
        lazy.genome = Genome::default().with_trait(Trait::Work, false);
        let average = Citizen::new(2, 0, Gender::Male); // 100 in savings

        lazy.bank_account.balance = 100.0;
        assert!(!lazy.looks_for_work(1.0)); // 100 breads put aside
        lazy.bank_account.balance = 9.0;
        assert!(lazy.looks_for_work(1.0)); // under 10 breads
        lazy.bank_account.balance = 100.0;
        lazy.food_reserve = 1.0;
        assert!(lazy.looks_for_work(1.0)); // hungry
        assert!(average.looks_for_work(1.0));
    }

    /// An adult aged 30, average on every trait, who ate today: no job, no partner.
    fn adult() -> Citizen {
        let mut citizen = Citizen::new(1, -30 * DAYS_PER_YEAR, Gender::Female);
        citizen.ate_today = true;
        citizen
    }

    #[test]
    fn after_an_evening_of_charcuterie_a_citizen_buys_only_the_missing_part_of_a_bread() {
        let mut citizen = adult();
        // 200 g of charcuterie feed 0.8 of a day: two thirds of a bread
        citizen.evening_food = MAX_CHARCUTERIE_PER_EVENING * CHARCUTERIE_FOOD_DAYS;
        assert!((citizen.bread_wanted() - 1.0 / 3.0).abs() < 1e-9);

        // With the third of a bread, the day is fed as with a whole one
        citizen.live_one_day(1.0 / 3.0);
        assert!(citizen.ate_today);
        assert_eq!(citizen.food_reserve, FOOD_RESERVE_DAYS);
        assert_eq!(citizen.evening_food, 0.0);
        assert_eq!(citizen.bread_wanted(), 1.0);

        // Without it, a third of a bread is a short day
        citizen.live_one_day(1.0 / 3.0);
        assert!(!citizen.ate_today);
        assert!(citizen.food_reserve < FOOD_RESERVE_DAYS);
    }

    #[test]
    fn after_a_litre_of_beer_a_citizen_buys_two_thirds_of_a_bread() {
        let mut citizen = adult();
        citizen.evening_food = MAX_BEER_PER_EVENING * BEER_FOOD_DAYS; // 0.4 of a day
        assert!((citizen.bread_wanted() - 2.0 / 3.0).abs() < 1e-9);

        citizen.live_one_day(2.0 / 3.0);
        assert!(citizen.ate_today);
        assert_eq!(citizen.food_reserve, FOOD_RESERVE_DAYS);
    }

    #[test]
    fn hunger_and_cold_spoil_the_day() {
        let mut citizen = adult();
        assert_eq!(citizen.daily_score(0, 1.0, false), 1.0); // fed

        citizen.cold = true;
        assert_eq!(citizen.daily_score(0, 1.0, false), 0.0);

        citizen.food_reserve = 1.0; // hungry, even after a bread
        assert_eq!(citizen.daily_score(0, 1.0, false), -3.0);
    }

    #[test]
    fn a_job_and_a_family_that_suit_the_genes_make_a_good_day() {
        let mut worker = adult();
        worker.genome = Genome::default().with_trait(Trait::Work, true);
        assert_eq!(worker.daily_score(0, 1.0, false), 0.0); // fed (+1) but jobless (-1)
        worker.employer = Some(0);
        assert_eq!(worker.daily_score(0, 1.0, false), 2.0);

        let mut lazy = adult();
        lazy.genome = Genome::default().with_trait(Trait::Work, false);
        assert_eq!(lazy.daily_score(0, 1.0, false), 2.0); // fed, and no job: just right

        let mut loving = adult();
        loving.genome = Genome::default().with_trait(Trait::Family, true);
        assert_eq!(loving.daily_score(0, 1.0, false), 0.0); // fed (+1) but single (-1)
        loving.partner_id = Some(2);
        assert_eq!(loving.daily_score(0, 1.0, true), 2.5); // a partner and a child
    }

    #[test]
    fn savings_reassure_the_stingy() {
        let mut stingy = adult(); // 100 in savings
        stingy.genome = Genome::default().with_trait(Trait::Spending, false);
        assert_eq!(stingy.daily_score(0, 1.0, false), 2.0); // over 30 breads put aside

        stingy.bank_account.balance = 15.0;
        assert_eq!(stingy.daily_score(0, 1.0, false), 1.5);

        let mut spender = adult();
        spender.genome = Genome::default().with_trait(Trait::Spending, true);
        let with_savings = spender.daily_score(0, 1.0, false);
        spender.bank_account.balance = 15.0;
        assert_eq!(spender.daily_score(0, 1.0, false), with_savings); // a spender does not care
    }

    #[test]
    fn the_outing_budget_is_a_share_of_the_savings_above_the_reserve() {
        let mut citizen = Citizen::new(1, 0, Gender::Female); // 100 in savings
        // At 0 on Spending and Foresight, 1 % a day of the 70 above a reserve of 30 breads
        assert!((citizen.outing_budget(1.0, 0) - 0.7).abs() < 1e-9);
        assert_eq!(citizen.outing_budget(4.0, 0), 0.0); // 30 breads cost 120: nothing to spare
        // Two children to settle: 15 more breads put aside for each
        assert!((citizen.outing_budget(1.0, 2) - 0.4).abs() < 1e-9);

        // At +1, 3.5 % a day, and the big spender does not keep their reserve
        citizen.genome = Genome::default().with_trait(Trait::Spending, true);
        assert!((citizen.outing_budget(1.0, 2) - 3.5).abs() < 1e-9);

        citizen.genome = Genome::default().with_trait(Trait::Spending, false);
        assert_eq!(citizen.outing_budget(1.0, 0), 0.0); // nothing for the stingy
    }

    #[test]
    fn a_provident_citizen_keeps_three_times_the_reserve_and_an_improvident_one_a_third() {
        let mut citizen = Citizen::new(1, 0, Gender::Female);
        assert!((citizen.reserve(1.0, 0) - 30.0).abs() < 1e-9);
        assert!((citizen.reserve(2.0, 2) - 120.0).abs() < 1e-9); // 60 breads at 2.0

        citizen.genome = Genome::default().with_trait(Trait::Foresight, true);
        assert!((citizen.reserve(1.0, 0) - 90.0).abs() < 1e-9);
        assert!((citizen.reserve(1.0, 2) - 180.0).abs() < 1e-9);

        citizen.genome = Genome::default().with_trait(Trait::Foresight, false);
        assert!((citizen.reserve(1.0, 0) - 10.0).abs() < 1e-9);
        assert!((citizen.reserve(1.0, 2) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn a_parent_gives_a_child_who_sets_up_home_its_share_of_what_was_put_aside() {
        let mut parent = Citizen::new(1, -45 * DAYS_PER_YEAR, Gender::Female);
        // 100 in savings, a reserve of 30 for herself and 15 for each of two children
        assert!((parent.dowry(1.0, 2) - 15.0).abs() < 1e-9);
        assert_eq!(parent.dowry(1.0, 0), 0.0);

        parent.bank_account.balance = 40.0; // only 10 put aside, for the two
        assert!((parent.dowry(1.0, 2) - 5.0).abs() < 1e-9);
        parent.bank_account.balance = 20.0; // not even her own reserve
        assert_eq!(parent.dowry(1.0, 2), 0.0);
    }

    #[test]
    fn a_citizen_follows_their_tastes_except_one_evening_in_ten() {
        let mut citizen = Citizen::new(1, -30 * DAYS_PER_YEAR, Gender::Female);
        citizen.tastes = [1, 0]; // charcuterie first, then beer
        let mut rng = StdRng::seed_from_u64(1);
        let evenings = 10_000;
        let charcuterie_first = (0..evenings)
            .filter(|_| citizen.evening_wishes(&mut rng)[0] == 1)
            .count();
        // Nine evenings in ten, and half of the whims
        let share = charcuterie_first as f64 / evenings as f64;
        assert!((share - 0.95).abs() < 0.01, "{share}");
    }

    #[test]
    fn newborns_rank_the_pleasures_in_every_order() {
        let mut rng = GeneRng::new(1);
        let beer_first = (0..1_000).filter(|_| draw_tastes(&mut rng)[0] == 0).count();
        assert!((400..600).contains(&beer_first), "{beer_first}");
    }

    #[test]
    fn a_spender_enjoys_an_evening_at_the_inn_and_misses_it_otherwise() {
        let spender_genome = Genome::default().with_trait(Trait::Spending, true);
        let mut spender = adult();
        spender.genome = spender_genome;
        assert_eq!(spender.daily_score(0, 1.0, false), 0.0); // fed (+1) but stayed home (-1)
        spender.went_out = true;
        assert_eq!(spender.daily_score(0, 1.0, false), 2.0);

        let mut average = adult();
        average.went_out = true;
        assert_eq!(average.daily_score(0, 1.0, false), 1.0); // at 0 on Spending, no matter

        let mut child = Citizen::new(2, 0, Gender::Male); // born today
        child.genome = spender_genome;
        child.ate_today = true;
        assert_eq!(child.daily_score(0, 1.0, false), 1.0); // children do not go to the inn
    }

    #[test]
    fn happiness_follows_the_daily_score_over_about_a_month() {
        let mut citizen = adult(); // Mood at 0: happiness starts at 0
        for _ in 0..30 {
            citizen.update_happiness(1.0);
        }
        // A thirtieth of the way each day: 1 - (29/30)^30, about 0.64 after a month
        let after_a_month = 1.0 - (29.0f64 / 30.0).powi(30);
        assert!((citizen.happiness - after_a_month).abs() < 1e-9);

        for _ in 0..300 {
            citizen.update_happiness(1.0);
        }
        assert!((citizen.happiness - 1.0).abs() < 0.001);
    }

    #[test]
    fn a_cheerful_citizen_returns_to_a_higher_level() {
        let mut cheerful = adult();
        cheerful.genome = Genome::default().with_trait(Trait::Mood, true);
        for _ in 0..365 {
            cheerful.update_happiness(0.0);
        }
        assert!((cheerful.happiness - 1.0).abs() < 0.001); // the level of the Mood trait
    }

    #[test]
    fn grief_fades_by_half_in_about_ten_weeks() {
        let mut citizen = adult();
        citizen.grief = GRIEF_PARTNER_OR_CHILD;
        for _ in 0..69 {
            citizen.update_happiness(0.0);
        }
        assert!((citizen.grief - 1.0).abs() < 0.01);
    }
}
