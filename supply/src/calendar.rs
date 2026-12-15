//! Time in the simulation. One period is one day; day 0 is the 1st of January.

/// A day number, counted from the start of the simulation (negative = before it).
pub type Day = i64;

pub const DAYS_PER_YEAR: Day = 365;

/// Winter runs from the 1st of November (day 304 of the year) to the 31st of March (day 89).
pub const WINTER_START: Day = 304;
pub const WINTER_END: Day = 89;
pub const WINTER_LENGTH: Day = DAYS_PER_YEAR - WINTER_START + WINTER_END + 1; // 151 days

/// Years are numbered from 1: days 0 to 364 are year 1.
pub fn year_of(day: Day) -> i64 {
    day.div_euclid(DAYS_PER_YEAR) + 1
}

/// Day of the year, from 0 (1st of January) to 364 (31st of December).
pub fn day_of_year(day: Day) -> Day {
    day.rem_euclid(DAYS_PER_YEAR)
}

/// How often something happens: a payment in a law (`every: month`), a line in a log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Every {
    Day,
    Week,
    Month,
    Year,
}

impl Every {
    pub const ALL: [Every; 4] = [Every::Day, Every::Week, Every::Month, Every::Year];

    /// The name used in law and log files.
    pub fn name(&self) -> &'static str {
        match self {
            Every::Day => "day",
            Every::Week => "week",
            Every::Month => "month",
            Every::Year => "year",
        }
    }

    pub fn from_name(name: &str) -> Option<Every> {
        Every::ALL.into_iter().find(|every| every.name() == name)
    }

    /// Length of the period in days (a month is 30 days).
    pub fn days(&self) -> Day {
        match self {
            Every::Day => 1,
            Every::Week => 7,
            Every::Month => 30,
            Every::Year => DAYS_PER_YEAR,
        }
    }

    /// Things happen on the last day of each period.
    pub fn is_due(&self, day: Day) -> bool {
        (day + 1) % self.days() == 0
    }
}

pub fn is_winter(day: Day) -> bool {
    let day = day_of_year(day);
    day >= WINTER_START || day <= WINTER_END
}

/// Days from tomorrow to the end of the winter that is under way or coming next.
/// On the last day of a winter, that is the next one.
pub fn days_until_winter_ends(day: Day) -> Day {
    let day = day_of_year(day);
    if day < WINTER_END {
        WINTER_END - day
    } else {
        DAYS_PER_YEAR - day + WINTER_END
    }
}

/// Winter days among them: the rest of this winter, or all of the next one.
pub fn winter_days_ahead(day: Day) -> Day {
    let day_in_year = day_of_year(day);
    if (WINTER_END..WINTER_START).contains(&day_in_year) {
        WINTER_LENGTH
    } else {
        days_until_winter_ends(day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winter_runs_from_november_to_march() {
        assert!(is_winter(0)); // 1st of January
        assert!(is_winter(89)); // 31st of March
        assert!(!is_winter(90)); // 1st of April
        assert!(!is_winter(303)); // 31st of October
        assert!(is_winter(304)); // 1st of November
        assert!(is_winter(365 + 10)); // January of year 2
        assert_eq!(WINTER_LENGTH, 151);
    }

    #[test]
    fn days_left_until_the_end_of_winter() {
        assert_eq!(days_until_winter_ends(0), 89); // from the 2nd of January to the 31st of March
        assert_eq!(winter_days_ahead(0), 89);
        assert_eq!(days_until_winter_ends(89), 365); // last day: the next winter ends in a year
        assert_eq!(winter_days_ahead(89), 151);
        assert_eq!(days_until_winter_ends(200), 254); // in summer
        assert_eq!(winter_days_ahead(200), 151);
        assert_eq!(winter_days_ahead(303), 151); // tomorrow, winter starts
        assert_eq!(days_until_winter_ends(304), 150); // first day of winter
        assert_eq!(winter_days_ahead(304), 150);
    }
}
