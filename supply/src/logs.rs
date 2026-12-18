//! Logs: a CSV file written while the simulation runs, one line per period.
//!
//! A YAML file says how often to write a line, and what goes in it:
//!
//! ```yaml
//! every: month
//! columns:
//!   - nation.population
//!   - price.bread
//!   - State.debt
//!   - bakery A.price
//!   - births
//!   - law.dividende national
//! ```
//!
//! `every` works as in the laws: a line on the last day of each day, week, month
//! (30 days) or year. Without it, a line every day.
//!
//! The columns use the names of the laws: `nation.<name>`, `price.<item>`,
//! `State.<name>`, and `<company name>.<name>` (what `self.<name>` gives in a rule about
//! that company). Fifteen names count what happened since the previous line: `births`,
//! `deaths`, `starved`, `cold`, `couples`, `dowries` (what a parent gave a child who set
//! up home), `evenings` (evenings out: beer, charcuterie), `raises` and `resignations`
//! (raises granted to employees whose household no longer made ends meet, and employees
//! who left because their company could not grant one),
//! `founded` and `closed` (companies founded by citizens, and closed for good),
//! `abandoned` (owners who left a company that could not pay them), `taken_over` and
//! `merged` (companies without owner taken over by an entrepreneur, or merged into a
//! public company), `nationalized` (companies without owner that a law keeps open as
//! public companies).
//! `law.<law name>` is the money a law moved since the previous line.
//!
//! The logs also read every statistic of the year (see `world/accounts.rs`), as
//! `nation.<name>`: GDP, prices, employment, inequality, public finances, demography.
//! The laws see only five of them.
//!
//! The logs also see what the laws cannot: the genes. `genes.<trait>` is the average of
//! a trait over the citizens, from -1 to +1; `genes.<trait>.low` and `genes.<trait>.high`
//! are the shares of citizens at -0.4 or less and at +0.4 or more (see genome.rs).
//! `happiness.<trait>.low` and `happiness.<trait>.high` are the average happiness of the
//! adults at either end of a trait: the lazy, the hard-working...

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::calendar::{Day, Every, year_of};
use crate::law::{EntityKind, EntityRef, ITEMS, NATION_FIELDS, World, entity_value};
use crate::world::{Nation, Report, STATISTICS, Trait};

/// Names that count what happened since the previous line.
const COUNTS: [&str; 15] = [
    "births",
    "deaths",
    "starved",
    "cold",
    "couples",
    "dowries",
    "evenings",
    "raises",
    "resignations",
    "founded",
    "closed",
    "abandoned",
    "taken_over",
    "merged",
    "nationalized",
];

/// A log file as written, before it is checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogText {
    every: Option<String>,
    columns: Vec<String>,
}

/// One column of the CSV file.
#[derive(Debug, PartialEq)]
enum Column {
    /// `nation.population`: a number about the whole nation
    Nation(String),
    /// `nation.gdp`, `nation.gini_income`: a statistic of the year that only the logs read
    Statistic(String),
    /// `price.bread`: the price of an item
    Price(String),
    /// `State.debt`, `bakery A.price`: a number about the State or a company
    Entity(EntityRef, String),
    /// `births`, `deaths`...: how many since the previous line
    Count(&'static str),
    /// `law.<name>`: money moved by the law since the previous line, the law being
    /// found by its place in the law file. None: no such law, the column stays at 0
    Law(Option<usize>),
    /// `genes.work`, `genes.work.low`, `genes.work.high`: a trait of the citizens
    Genes(Trait, GeneMeasure),
    /// `happiness.work.low`, `happiness.work.high`: the average happiness of the adults
    /// at one end of a trait (never `GeneMeasure::Average`)
    Happiness(Trait, GeneMeasure),
}

/// What a `genes.` column says about a trait.
#[derive(Debug, PartialEq)]
enum GeneMeasure {
    /// The average over the citizens, from -1 to +1
    Average,
    /// The share of citizens at -0.4 or less (« fainéant », « radin »...)
    Low,
    /// The share of citizens at +0.4 or more (« travailleur », « consumériste »...)
    High,
}

/// What to write, as read from a log file and checked.
pub struct LogPlan {
    pub every: Every,
    /// The names as written in the file, for the first line of the CSV
    names: Vec<String>,
    columns: Vec<Column>,
    /// Columns that name a law the law file does not have: they stay at 0
    pub warnings: Vec<String>,
}

impl LogPlan {
    /// Reads and checks a log file. `companies` and `laws` are the names of the companies
    /// and of the laws, in their order: the columns may name them.
    pub fn read(text: &str, companies: &[String], laws: &[String]) -> Result<LogPlan, String> {
        let text: LogText = serde_saphyr::from_str(text).map_err(|error| error.to_string())?;
        let every = match &text.every {
            None => Every::Day,
            Some(every) => Every::from_name(every).ok_or_else(|| {
                let known: Vec<&str> = Every::ALL.iter().map(|every| every.name()).collect();
                format!("unknown period `{every}` (known: {})", known.join(", "))
            })?,
        };
        if text.columns.is_empty() {
            return Err("a log needs at least one column".to_string());
        }

        let mut columns = Vec::new();
        let mut warnings = Vec::new();
        for name in &text.columns {
            let column = read_column(name, companies, laws)?;
            if column == Column::Law(None) {
                warnings.push(format!(
                    "`{name}`: no law of that name, the column stays at 0"
                ));
            }
            columns.push(column);
        }
        Ok(LogPlan {
            every,
            names: text.columns,
            columns,
            warnings,
        })
    }
}

/// Turns one name of the log file into a column, or explains what is wrong with it.
fn read_column(name: &str, companies: &[String], laws: &[String]) -> Result<Column, String> {
    if let Some(count) = COUNTS.into_iter().find(|count| *count == name) {
        return Ok(Column::Count(count));
    }
    if let Some(law) = name.strip_prefix("law.") {
        return Ok(Column::Law(laws.iter().position(|known| known == law)));
    }
    if let Some(field) = name.strip_prefix("nation.") {
        if STATISTICS.contains(&field) && !NATION_FIELDS.contains(&field) {
            return Ok(Column::Statistic(field.to_string()));
        }
        let known: Vec<&str> = NATION_FIELDS
            .iter()
            .chain(
                STATISTICS
                    .iter()
                    .filter(|name| !NATION_FIELDS.contains(name)),
            )
            .copied()
            .collect();
        check(name, field, &known)?;
        return Ok(Column::Nation(field.to_string()));
    }
    if let Some(item) = name.strip_prefix("price.") {
        check(name, item, &ITEMS)?;
        return Ok(Column::Price(item.to_string()));
    }
    if let Some(genes) = name.strip_prefix("genes.") {
        return read_genes_column(name, genes);
    }
    if let Some(happiness) = name.strip_prefix("happiness.") {
        return read_happiness_column(name, happiness);
    }

    // `State.debt`, `bakery A.price`: who, then one of its names after the last dot
    let Some((who, field)) = name.rsplit_once('.') else {
        return Err(format!(
            "unknown column `{name}` (columns: nation.<name>, price.<item>, State.<name>, \
             <company>.<name>, law.<law>, genes.<trait>, happiness.<trait>.low, {})",
            COUNTS.join(", ")
        ));
    };
    let (entity, kind) = if who == "State" {
        (EntityRef::State, EntityKind::State)
    } else {
        match companies.iter().position(|company| company == who) {
            Some(index) => (EntityRef::Company(index), EntityKind::Company),
            None => {
                return Err(format!(
                    "`{name}`: no company named \"{who}\" (companies: {})",
                    companies.join(", ")
                ));
            }
        }
    };
    check(name, field, &kind.names())?;
    Ok(Column::Entity(entity, field.to_string()))
}

/// `work`, `work.low` or `work.high`: what comes after `genes.` in a column name.
fn read_genes_column(name: &str, genes: &str) -> Result<Column, String> {
    let (trait_name, measure) = match genes.split_once('.') {
        None => (genes, GeneMeasure::Average),
        Some((trait_name, "low")) => (trait_name, GeneMeasure::Low),
        Some((trait_name, "high")) => (trait_name, GeneMeasure::High),
        Some((_, other)) => {
            return Err(format!(
                "`{name}`: unknown name `{other}` (genes.<trait>, genes.<trait>.low, \
                 genes.<trait>.high)"
            ));
        }
    };
    Ok(Column::Genes(read_trait(name, trait_name)?, measure))
}

/// `work.low` or `work.high`: what comes after `happiness.` in a column name.
fn read_happiness_column(name: &str, happiness: &str) -> Result<Column, String> {
    let (trait_name, measure) = match happiness.split_once('.') {
        Some((trait_name, "low")) => (trait_name, GeneMeasure::Low),
        Some((trait_name, "high")) => (trait_name, GeneMeasure::High),
        _ => {
            return Err(format!(
                "`{name}`: name an end of a trait (happiness.<trait>.low, \
                 happiness.<trait>.high)"
            ));
        }
    };
    Ok(Column::Happiness(read_trait(name, trait_name)?, measure))
}

/// The trait a column names, or an error that lists the traits.
fn read_trait(name: &str, trait_name: &str) -> Result<Trait, String> {
    let known: Vec<&str> = Trait::ALL.iter().map(|t| t.name()).collect();
    check(name, trait_name, &known)?;
    Ok(Trait::from_name(trait_name).unwrap()) // checked just above
}

/// Ok if `part` is one of the `known` names; otherwise an error that lists them.
fn check(name: &str, part: &str, known: &[&str]) -> Result<(), String> {
    if known.contains(&part) {
        Ok(())
    } else {
        Err(format!(
            "`{name}`: unknown name `{part}` (known: {})",
            known.join(", ")
        ))
    }
}

impl Column {
    /// The value of the column today. `period` is what happened since the previous line.
    fn value(&self, nation: &Nation, period: &Report) -> f64 {
        // What the laws see; only the genes columns look at the nation itself
        let world: &dyn World = nation;
        match self {
            Column::Nation(name) => world.nation(name),
            Column::Statistic(name) => nation.statistic(name),
            Column::Price(item) => world.price(item),
            Column::Entity(entity, name) => entity_value(world, *entity, name),
            Column::Count(name) => f64::from(match *name {
                "births" => period.births,
                "deaths" => period.deaths,
                "starved" => period.starved,
                "cold" => period.cold,
                "couples" => period.couples,
                "dowries" => period.dowries,
                "evenings" => period.evenings,
                "raises" => period.raises,
                "resignations" => period.resignations,
                "founded" => period.founded,
                "closed" => period.closed,
                "abandoned" => period.abandoned,
                "taken_over" => period.taken_over,
                "merged" => period.merged,
                "nationalized" => period.nationalized,
                _ => 0, // the names were checked when the file was read
            }),
            Column::Law(None) => 0.0,
            Column::Law(Some(index)) => period.law_payments.get(*index).copied().unwrap_or(0.0),
            Column::Genes(t, GeneMeasure::Average) => nation.trait_average(*t),
            Column::Genes(t, GeneMeasure::Low) => nation.share_of_citizens(|c| c.genome.is_low(*t)),
            Column::Genes(t, GeneMeasure::High) => {
                nation.share_of_citizens(|c| c.genome.is_high(*t))
            }
            Column::Happiness(t, GeneMeasure::Low) => {
                nation.adults_happiness(|c| c.genome.is_low(*t))
            }
            Column::Happiness(t, _) => nation.adults_happiness(|c| c.genome.is_high(*t)),
        }
    }
}

/// Where the CSV file goes: next to the log file, named after it, the laws and the seed.
/// `logs/economie.yaml`, `laws/sans_dividende.yaml`, 42 → `logs/economie_sans_dividende_42.csv`
pub fn csv_path(log_file: &str, law_file: &str, seed: u64) -> PathBuf {
    let name = |path: &str| {
        Path::new(path)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("log")
            .to_string()
    };
    Path::new(log_file).with_file_name(format!("{}_{}_{seed}.csv", name(log_file), name(law_file)))
}

/// A CSV file being written: one line at the end of each period.
pub struct Log {
    plan: LogPlan,
    file: BufWriter<File>,
    pub path: PathBuf,
    /// What happened since the previous line
    period: Report,
    /// Days counted in `period`
    days: Day,
    /// Lines written, apart from the first one (the names of the columns)
    pub lines: usize,
}

impl Log {
    /// Creates the CSV file and writes its first line: `year`, `day`, then the columns.
    pub fn create(plan: LogPlan, path: PathBuf) -> io::Result<Log> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = BufWriter::new(File::create(&path)?);
        let mut names = vec!["year".to_string(), "day".to_string()];
        names.extend(plan.names.iter().map(|name| csv_text(name)));
        writeln!(file, "{}", names.join(","))?;
        Ok(Log {
            plan,
            file,
            path,
            period: Report::default(),
            days: 0,
            lines: 0,
        })
    }

    /// Adds one day to the period; on its last day, writes a line.
    pub fn record(&mut self, nation: &Nation, today: &Report) -> io::Result<()> {
        self.period.add(today);
        self.days += 1;
        if self.plan.every.is_due(nation.day) {
            self.write_line(nation)?;
        }
        Ok(())
    }

    /// Writes the line of a period cut short, when the simulation stops in the middle of
    /// one, then saves the file.
    pub fn finish(&mut self, nation: &Nation) -> io::Result<()> {
        if self.days > 0 {
            self.write_line(nation)?;
        }
        self.file.flush()
    }

    fn write_line(&mut self, nation: &Nation) -> io::Result<()> {
        let day = nation.day;
        // `day` counts the days since the start: 30, 60, 90... for a log every month
        let mut values = vec![year_of(day).to_string(), (day + 1).to_string()];
        for column in &self.plan.columns {
            values.push(number(column.value(nation, &self.period)));
        }
        writeln!(self.file, "{}", values.join(","))?;
        self.period = Report::default();
        self.days = 0;
        self.lines += 1;
        Ok(())
    }
}

/// A number for the CSV file: 4 decimals at most, without useless zeros (0.55, 295).
fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// A name for the CSV file, in quotes if it holds a comma or a quote.
fn csv_text(name: &str) -> String {
    if name.contains(',') || name.contains('"') {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::GeneRng;
    use rand::{SeedableRng, rngs::StdRng};

    fn companies() -> Vec<String> {
        vec!["farm".to_string(), "bakery A".to_string()]
    }

    fn laws() -> Vec<String> {
        vec!["dividende".to_string(), "aide".to_string()]
    }

    fn error(text: &str) -> String {
        match LogPlan::read(text, &companies(), &laws()) {
            Ok(_) => "no error".to_string(),
            Err(error) => error,
        }
    }

    #[test]
    fn a_log_file_gives_the_period_and_the_columns() {
        let text = "
every: month
columns:
  - nation.population
  - price.bread
  - State.debt
  - bakery A.price
  - bakery A.employees
  - births
  - law.aide
";
        let plan = LogPlan::read(text, &companies(), &laws()).unwrap();
        assert_eq!(plan.every, Every::Month);
        assert_eq!(
            plan.columns,
            vec![
                Column::Nation("population".to_string()),
                Column::Price("bread".to_string()),
                Column::Entity(EntityRef::State, "debt".to_string()),
                Column::Entity(EntityRef::Company(1), "price".to_string()),
                Column::Entity(EntityRef::Company(1), "employees".to_string()),
                Column::Count("births"),
                Column::Law(Some(1)),
            ]
        );
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn without_every_a_line_is_written_each_day() {
        let plan = LogPlan::read("columns: [births]", &companies(), &laws()).unwrap();
        assert_eq!(plan.every, Every::Day);
    }

    #[test]
    fn a_law_missing_from_the_law_file_gives_a_column_of_zeros_and_a_warning() {
        let plan = LogPlan::read("columns: [law.prime]", &companies(), &laws()).unwrap();
        assert_eq!(plan.columns, vec![Column::Law(None)]);
        assert_eq!(
            plan.warnings,
            vec!["`law.prime`: no law of that name, the column stays at 0"]
        );
    }

    #[test]
    fn mistakes_in_a_log_file_are_explained() {
        assert_eq!(
            error("every: monthly\ncolumns: [births]"),
            "unknown period `monthly` (known: day, week, month, year)"
        );
        // The known names: the laws' ones, then the statistics only the logs read
        let unknown = error("columns: [nation.people]");
        assert!(
            unknown.starts_with(
                "`nation.people`: unknown name `people` (known: population, adults, children,"
            ),
            "{unknown}"
        );
        assert!(
            unknown.contains("public_debt_ratio, gdp, real_gdp"),
            "{unknown}"
        );
        assert_eq!(
            error("columns: [price.cake]"),
            "`price.cake`: unknown name `cake` (known: bread, flour, wheat, water, salt, logs, \
             firewood, beer, bran, pork, charcuterie)"
        );
        assert_eq!(
            error("columns: [bakery C.price]"),
            "`bakery C.price`: no company named \"bakery C\" (companies: farm, bakery A)"
        );
        assert_eq!(
            error("columns: [farm.colour]"),
            "`farm.colour`: unknown name `colour` (known: money, spare_money, price, cost, wage, \
             debt, workers, private, ownerless, age, profit, wages, credit, rivals, employees, \
             owner, public)"
        );
        assert_eq!(
            error("columns: [State.money]"),
            "`State.money`: unknown name `money` (known: treasury, debt)"
        );
        assert_eq!(
            error("columns: [genes.courage]"),
            "`genes.courage`: unknown name `courage` (known: spending, work, family, solidarity, \
             mood, daring, foresight)"
        );
        assert_eq!(
            error("columns: [genes.work.middle]"),
            "`genes.work.middle`: unknown name `middle` (genes.<trait>, genes.<trait>.low, \
             genes.<trait>.high)"
        );
        assert_eq!(
            error("columns: [happiness.work]"),
            "`happiness.work`: name an end of a trait (happiness.<trait>.low, \
             happiness.<trait>.high)"
        );
        assert_eq!(
            error("columns: [happiness.courage.low]"),
            "`happiness.courage.low`: unknown name `courage` (known: spending, work, family, \
             solidarity, mood, daring, foresight)"
        );
        assert!(error("columns: [population]").starts_with("unknown column `population`"));
        assert_eq!(error("columns: []"), "a log needs at least one column");
    }

    #[test]
    fn a_genes_column_names_a_trait_and_what_to_measure() {
        let text = "columns: [genes.work, genes.daring.low, genes.mood.high]";
        let plan = LogPlan::read(text, &companies(), &laws()).unwrap();
        assert_eq!(
            plan.columns,
            vec![
                Column::Genes(Trait::Work, GeneMeasure::Average),
                Column::Genes(Trait::Daring, GeneMeasure::Low),
                Column::Genes(Trait::Mood, GeneMeasure::High),
            ]
        );
    }

    #[test]
    fn a_happiness_column_names_an_end_of_a_trait() {
        let text = "columns: [happiness.work.low, happiness.daring.high, nation.happiness]";
        let plan = LogPlan::read(text, &companies(), &laws()).unwrap();
        assert_eq!(
            plan.columns,
            vec![
                Column::Happiness(Trait::Work, GeneMeasure::Low),
                Column::Happiness(Trait::Daring, GeneMeasure::High),
                Column::Nation("happiness".to_string()),
            ]
        );
    }

    #[test]
    fn genes_columns_describe_the_citizens_of_the_day() {
        let mut rng = StdRng::seed_from_u64(1);
        let nation = crate::world::create_nation(20, &mut rng, GeneRng::new(1));
        let traits: Vec<f64> = nation
            .citizens
            .iter()
            .map(|c| c.genome.trait_value(Trait::Work))
            .collect();
        let count = traits.len() as f64;
        let value =
            |measure| Column::Genes(Trait::Work, measure).value(&nation, &Report::default());

        let average = traits.iter().sum::<f64>() / count;
        let low = traits.iter().filter(|&&t| t <= -0.4).count() as f64 / count;
        let high = traits.iter().filter(|&&t| t >= 0.4).count() as f64 / count;
        assert_eq!(value(GeneMeasure::Average), average);
        assert_eq!(value(GeneMeasure::Low), low);
        assert_eq!(value(GeneMeasure::High), high);
    }

    #[test]
    fn the_shipped_log_files_are_valid() {
        let mut rng = StdRng::seed_from_u64(1);
        let nation = crate::world::create_nation(20, &mut rng, GeneRng::default());
        let companies: Vec<String> = nation
            .companies
            .iter()
            .map(|company| company.factory.name.clone())
            .collect();
        let laws: Vec<String> =
            crate::law::Legislation::parse(include_str!("../laws/default.yaml"))
                .unwrap()
                .laws
                .into_iter()
                .map(|law| law.name)
                .collect();
        for (text, every) in [
            (include_str!("../logs/economie.yaml"), Every::Month),
            (include_str!("../logs/genome.yaml"), Every::Year),
            (include_str!("../logs/bonheur.yaml"), Every::Month),
            (include_str!("../logs/annuel.yaml"), Every::Year),
        ] {
            let plan = LogPlan::read(text, &companies, &laws).unwrap();
            assert_eq!(plan.every, every);
            assert!(plan.warnings.is_empty());
        }
    }

    #[test]
    fn the_csv_file_is_named_after_the_log_the_laws_and_the_seed() {
        assert_eq!(
            csv_path("logs/economie.yaml", "laws/sans_dividende.yaml", 42),
            PathBuf::from("logs/economie_sans_dividende_42.csv")
        );
    }

    #[test]
    fn numbers_lose_their_useless_zeros() {
        assert_eq!(number(0.55), "0.55");
        assert_eq!(number(295.0), "295");
        assert_eq!(number(1000.0), "1000");
        assert_eq!(number(0.0), "0");
        assert_eq!(number(-0.00001), "0");
        assert_eq!(number(1.234_56), "1.2346");
    }

    #[test]
    fn a_line_tells_what_happened_since_the_previous_one() {
        let mut rng = StdRng::seed_from_u64(1);
        let mut nation = crate::world::create_nation(20, &mut rng, GeneRng::default());
        let companies: Vec<String> = nation
            .companies
            .iter()
            .map(|company| company.factory.name.clone())
            .collect();
        let text = "
every: week
columns:
  - nation.population
  - births
  - law.aide
";
        let plan = LogPlan::read(text, &companies, &laws()).unwrap();
        let path = std::env::temp_dir().join("rust_supply_log_test.csv");
        let mut log = Log::create(plan, path.clone()).unwrap();

        // Ten days, each with one birth and 2.5 paid by the second law; the simulation
        // stops on day 10, in the middle of the second week
        for day in 0..10 {
            nation.day = day;
            let today = Report {
                births: 1,
                law_payments: vec![0.0, 2.5],
                ..Default::default()
            };
            log.record(&nation, &today).unwrap();
        }
        log.finish(&nation).unwrap();

        let population = nation.citizens.len();
        assert_eq!(log.lines, 2);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!(
                "year,day,nation.population,births,law.aide\n\
                 1,7,{population},7,17.5\n\
                 1,10,{population},3,7.5\n"
            )
        );
        fs::remove_file(&path).unwrap();
    }
}
