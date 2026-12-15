//! Citizens: birth, food, couples and death. Everything here is biology or
//! personal behaviour, not law.

use rand::{Rng, rngs::StdRng};

use super::economy::BankAccount;
use crate::calendar::{DAYS_PER_YEAR, Day};

// Demography settings
pub const ADULT_AGE: u32 = 18; // can work, pays for own food, can form a couple
pub const PREGNANCY_DAYS: Day = 270;
pub const BREASTFEEDING_DAYS: Day = 365; // no new pregnancy during this time (tunable)
pub const COUPLE_CHANCE_PER_DAY: f64 = 1.0 / 730.0; // lower = later couples = fewer children (tunable)
pub const MAX_AGE_GAP: u32 = 10; // max age difference inside a couple
pub const MARRY_SAVINGS_BREADS: f64 = 3.0; // a couple needs savings worth 60 breads to set up a home
pub const FOOD_RESERVE_DAYS: f64 = 3.0; // a well-fed citizen survives 30 days without bread (tunable)
pub const BREAD_FOOD_DAYS: f64 = 1.2; // a bread feeds a bit more than a day: eating daily rebuilds the reserve
pub const HUNGRY_BELOW: f64 = 2.0; // reserve under this (3 days missed): pays any price
pub const FAMINE_BELOW: f64 = 2.0; // reserve under this (10 days missed): a woman cannot conceive

// Heating settings
pub const WOOD_PER_HOUSEHOLD: f64 = 15.0; // kg of firewood a household burns on a winter day (about 5 stères a winter)
pub const COLD_DEATH_FACTOR: f64 = 5.0; // a day without heating multiplies the risk of dying that day (an assumption)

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

/// A pregnancy in progress: who the father is and when the baby is due.
#[derive(Debug, Clone, Copy)]
pub struct Pregnancy {
    pub father_id: u32,
    pub due_day: Day,
}

#[derive(Debug)]
pub struct Citizen {
    pub id: u32,
    /// Day of birth (negative for citizens born before the simulation started)
    pub birth_day: Day,
    pub gender: Gender,
    pub bank_account: BankAccount,
    /// Above this price the citizen does not buy bread (unless hungry)
    pub max_bread_price: f64,
    pub mother_id: Option<u32>,
    pub father_id: Option<u32>,
    pub partner_id: Option<u32>,
    pub pregnancy: Option<Pregnancy>,
    /// A mother cannot get pregnant again before this day (breastfeeding)
    pub fertile_from_day: Day,
    /// Days the citizen can still live without eating. Dies at 0.
    pub food_reserve: f64,
    /// Index of the company the citizen works for
    pub employer: Option<usize>,
    /// Day the citizen was hired (meaningful only with an employer)
    pub hired_day: Day,
    /// Wage received today (0 without a job)
    pub wage_today: f64,
    /// True if the citizen's household could not heat their home today (winter only)
    pub cold: bool,
}

impl Citizen {
    pub fn new(id: u32, birth_day: Day, gender: Gender, rng: &mut StdRng) -> Citizen {
        Citizen {
            id,
            birth_day,
            gender,
            bank_account: BankAccount::new(),
            max_bread_price: Citizen::random_max_price(rng),
            mother_id: None,
            father_id: None,
            partner_id: None,
            pregnancy: None,
            fertile_from_day: 0,
            food_reserve: FOOD_RESERVE_DAYS,
            employer: None,
            hired_day: 0,
            wage_today: 0.0,
            cold: false,
        }
    }

    /// Each citizen has their own max price, between 0.50 and 3.00. This creates
    /// a demand curve: the more expensive the bread, the fewer buyers.
    pub fn random_max_price(rng: &mut StdRng) -> f64 {
        0.5 + rng.random::<f64>() * 2.5
    }

    /// Chance of dying today of age or illness. A day without heating multiplies it:
    /// babies and the old, already the most at risk, are the ones the cold kills most.
    pub fn death_chance_today(&self, today: Day) -> f64 {
        let chance = daily_chance(yearly_death_chance(self.age(today)));
        if self.cold {
            (chance * COLD_DEATH_FACTOR).min(1.0)
        } else {
            chance
        }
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

    /// Each day uses one day of food reserve. A bread gives a bit more than one day,
    /// so eating every day slowly rebuilds the reserve, and half rations slowly empty it.
    pub fn live_one_day(&mut self, fed: bool) {
        self.food_reserve -= 1.0;
        if fed {
            self.food_reserve = (self.food_reserve + BREAD_FOOD_DAYS).min(FOOD_RESERVE_DAYS);
        }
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

/// Can these two singles form a couple?
pub fn can_form_couple(woman: &Citizen, man: &Citizen, today: Day, bread_price: f64) -> bool {
    let age_gap = woman.age(today).abs_diff(man.age(today));
    let savings = woman.bank_account.balance + man.bank_account.balance;
    age_gap <= MAX_AGE_GAP
        && savings >= MARRY_SAVINGS_BREADS * bread_price
        && !are_related(woman, man)
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;

    use super::*;

    fn rng() -> StdRng {
        StdRng::seed_from_u64(1)
    }

    #[test]
    fn cold_multiplies_the_risk_of_dying() {
        let mut baby = Citizen::new(1, 0, Gender::Female, &mut rng());
        let mut adult = Citizen::new(2, -30 * DAYS_PER_YEAR, Gender::Male, &mut rng());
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
        let citizen = Citizen::new(1, -25 * DAYS_PER_YEAR, Gender::Female, &mut rng());

        assert_eq!(citizen.age(0), 25);
        assert_eq!(citizen.age(DAYS_PER_YEAR - 1), 25);
        assert_eq!(citizen.age(DAYS_PER_YEAR), 26);
    }

    #[test]
    fn eating_every_day_keeps_the_reserve_full() {
        let mut citizen = Citizen::new(1, 0, Gender::Female, &mut rng());
        for _ in 0..100 {
            citizen.live_one_day(true);
        }
        assert_eq!(citizen.food_reserve, FOOD_RESERVE_DAYS);
    }

    #[test]
    fn eating_every_other_day_slowly_empties_the_reserve() {
        let mut citizen = Citizen::new(1, 0, Gender::Female, &mut rng());
        for day in 0..20 {
            citizen.live_one_day(day % 2 == 1);
        }
        // 20 days used, 10 breads eaten: 30 - 20 + 12 = 22
        assert!((citizen.food_reserve - 22.0).abs() < 1e-9);
        assert!(citizen.is_hungry());
    }

    #[test]
    fn siblings_and_parents_are_related() {
        let mut rng = rng();
        let mother = Citizen::new(1, -30 * DAYS_PER_YEAR, Gender::Female, &mut rng);
        let father = Citizen::new(2, -30 * DAYS_PER_YEAR, Gender::Male, &mut rng);
        let mut child_1 = Citizen::new(3, 0, Gender::Male, &mut rng);
        let mut child_2 = Citizen::new(4, 0, Gender::Female, &mut rng);
        let stranger = Citizen::new(5, 0, Gender::Male, &mut rng);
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
    fn couple_needs_small_age_gap_and_savings() {
        let mut rng = rng();
        let woman = Citizen::new(1, -20 * DAYS_PER_YEAR, Gender::Female, &mut rng);
        let man = Citizen::new(2, -25 * DAYS_PER_YEAR, Gender::Male, &mut rng);
        let old_man = Citizen::new(3, -40 * DAYS_PER_YEAR, Gender::Male, &mut rng);
        let mut poor_man = Citizen::new(4, -25 * DAYS_PER_YEAR, Gender::Male, &mut rng);
        poor_man.bank_account.balance = -100.0;

        assert!(can_form_couple(&woman, &man, 0, 1.0));
        assert!(!can_form_couple(&woman, &old_man, 0, 1.0));
        assert!(!can_form_couple(&woman, &poor_man, 0, 1.0));
    }
}
