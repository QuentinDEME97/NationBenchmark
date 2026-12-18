//! The report: a web page that shows simulations once they have run, from their CSV logs
//! (see `logs/annuel.yaml`).
//!
//! Usage: cargo run --release --bin rapport -- [-o rapport.html] logs/annuel_default_*.csv
//!
//! Each CSV file is one simulation. Its name gives its law file and its seed
//! (`annuel_default_42.csv`): the simulations of one law file form a group. Each chart
//! draws every seed as a thin line and the median of the group as a thick one, since we
//! judge on several seeds. The page works offline: its data, styles and script are inside.

// Nested `if`s are kept on purpose: they read more easily than long chained conditions.
#![allow(clippy::collapsible_if)]

use std::path::Path;
use std::{env, fs, process};

/// The page: its styles, and the script that draws everything from the report's data.
const PAGE: &str = include_str!("page.html");
/// Where the data goes in the page.
const DATA_MARK: &str = "__REPORT__";
/// A chart keeps at most this many points a line: a daily log is thinned out.
const MAX_POINTS: usize = 1_200;
/// Groups get the colors of the palette in order: at most this many.
const MAX_GROUPS: usize = 8;

/// How a value reads.
#[derive(Clone, Copy)]
enum Format {
    /// A number of people, companies, events
    Count,
    /// Money, or a price
    Money,
    /// A share, written in %
    Percent,
    /// Per 1 000
    PerThousand,
    /// Years
    Years,
    /// A plain number with two decimals
    Ratio,
    /// An index (100 in year 1)
    Index,
    /// Days
    Days,
}

impl Format {
    fn name(&self) -> &'static str {
        match self {
            Format::Count => "count",
            Format::Money => "money",
            Format::Percent => "percent",
            Format::PerThousand => "per_thousand",
            Format::Years => "years",
            Format::Ratio => "ratio",
            Format::Index => "index",
            Format::Days => "days",
        }
    }
}

/// The themes of the report, in their order. Columns the report does not know go last.
const THEMES: [&str; 7] = [
    "Population",
    "Production et prix",
    "Monnaie et crédit",
    "Travail et niveau de vie",
    "L'État",
    "Les entreprises",
    "Autres colonnes",
];
const OTHER_THEME: usize = 6;

/// What the report knows of a column: its title, what it measures, how it reads, and its
/// theme (a position in `THEMES`).
struct Known {
    column: &'static str,
    title: &'static str,
    about: &'static str,
    format: Format,
    theme: usize,
}

const fn known(
    column: &'static str,
    title: &'static str,
    about: &'static str,
    format: Format,
    theme: usize,
) -> Known {
    Known {
        column,
        title,
        about,
        format,
        theme,
    }
}

/// The columns of `logs/annuel.yaml` and a few more, in the order of the report.
#[rustfmt::skip]
const KNOWN: &[Known] = &[
    known("nation.population", "Population", "habitants", Format::Count, 0),
    known("nation.children", "Enfants", "moins de 18 ans", Format::Count, 0),
    known("births", "Naissances", "depuis la ligne précédente", Format::Count, 0),
    known("deaths", "Décès", "depuis la ligne précédente", Format::Count, 0),
    known("starved", "Morts de faim", "depuis la ligne précédente", Format::Count, 0),
    known("couples", "Couples formés", "depuis la ligne précédente", Format::Count, 0),
    known("dowries", "Dots", "données par un parent à un enfant qui s'installe", Format::Count, 0),
    known("nation.birth_rate", "Natalité", "naissances pour 1 000 habitants", Format::PerThousand, 0),
    known("nation.death_rate", "Mortalité", "décès pour 1 000 habitants", Format::PerThousand, 0),
    known("nation.infant_mortality", "Mortalité infantile", "pour 1 000 naissances, sur les dix dernières années", Format::PerThousand, 0),
    known("nation.life_expectancy", "Espérance de vie à la naissance", "table de mortalité des dix dernières années", Format::Years, 0),
    known("nation.fertility", "Indice de fécondité", "enfants par femme, sur les dix dernières années", Format::Ratio, 0),
    known("nation.union_age", "Âge à la première union", "des femmes, sur les dix dernières années", Format::Years, 0),
    known("nation.gdp", "PIB", "consommation des ménages et variation des stocks", Format::Money, 1),
    known("nation.real_gdp", "PIB réel", "aux prix de l'an 1", Format::Money, 1),
    known("nation.gdp_growth", "Croissance du PIB réel", "sur un an", Format::Percent, 1),
    known("nation.gdp_per_capita", "PIB par habitant", "par an", Format::Money, 1),
    known("nation.gdp_per_capita_breads", "PIB par habitant en pains", "pains par jour", Format::Ratio, 1),
    known("nation.wage_share", "Part des salaires", "dans la valeur ajoutée", Format::Percent, 1),
    known("nation.cpi", "Indice des prix", "100 à l'an 1", Format::Index, 1),
    known("nation.inflation", "Inflation", "sur un an", Format::Percent, 1),
    known("price.bread", "Prix du pain", "la pièce", Format::Money, 1),
    known("price.wheat", "Prix du blé", "le kilo", Format::Money, 1),
    known("price.flour", "Prix de la farine", "le kilo", Format::Money, 1),
    known("price.firewood", "Prix du bois", "le kilo", Format::Money, 1),
    known("price.beer", "Prix de la bière", "le litre", Format::Money, 1),
    known("price.bran", "Prix du son", "le kilo, vendu par les moulins", Format::Money, 1),
    known("price.pork", "Prix du porc", "le kilo", Format::Money, 1),
    known("price.charcuterie", "Prix de la charcuterie", "le kilo", Format::Money, 1),
    known("nation.meat_per_capita", "Charcuterie consommée", "kilos par habitant et par an", Format::Ratio, 1),
    known("evenings", "Soirées dehors", "bière ou charcuterie, depuis la ligne précédente", Format::Count, 1),
    known("nation.money_supply", "Masse monétaire", "argent des citoyens et des entreprises, moyenne de l'année", Format::Money, 2),
    known("nation.money_velocity", "Vitesse de la monnaie", "PIB / masse monétaire", Format::Ratio, 2),
    known("nation.real_interest_rate", "Taux d'intérêt réel", "taux de la banque moins l'inflation", Format::Percent, 2),
    known("nation.bank_rate", "Taux de la banque", "prêts pour les salaires et les intrants, au 31 décembre", Format::Percent, 2),
    known("nation.founding_rate", "Taux des prêts de fondation", "pour fonder ou reprendre une entreprise, au 31 décembre", Format::Percent, 2),
    known("nation.credit_ratio", "Crédit aux entreprises", "en part du PIB", Format::Percent, 2),
    known("nation.loans", "Prêts aux entreprises", "ce qu'elles doivent à la banque", Format::Money, 2),
    known("nation.money", "Argent de la nation", "citoyens, entreprises et État", Format::Money, 2),
    known("nation.unemployment_rate", "Taux de chômage", "jours à chercher un emploi / jours actifs, sur l'année (BIT)", Format::Percent, 3),
    known("nation.employment_rate", "Taux d'emploi", "jours travaillés / jours vécus par les adultes, sur l'année", Format::Percent, 3),
    known("nation.wage", "Salaire moyen", "par jour, au 31 décembre", Format::Money, 3),
    known("nation.median_wage", "Salaire médian", "par jour travaillé, sur l'année", Format::Money, 3),
    known("raises", "Augmentations", "accordées à un salarié dont le ménage manquait de quelque chose", Format::Count, 3),
    known("resignations", "Démissions", "faute d'augmentation", Format::Count, 3),
    known("nation.real_wage", "Salaire réel", "moyen de l'année, aux prix de l'an 1", Format::Money, 3),
    known("nation.welfare_ratio", "Ratio de bien-être", "un an de salaire / un an de pain et de bois pour 4", Format::Ratio, 3),
    known("nation.disposable_income", "Revenu disponible", "par habitant et par an", Format::Money, 3),
    known("nation.gini_income", "Gini du niveau de vie", "0 : égalité ; 1 : un seul a tout", Format::Ratio, 3),
    known("nation.gini_wealth", "Gini du patrimoine", "épargne des ménages", Format::Ratio, 3),
    known("nation.poverty_rate", "Taux de pauvreté", "sous 60 % du niveau de vie médian", Format::Percent, 3),
    known("nation.food_insecurity", "Insécurité alimentaire", "part des habitants qui ont faim", Format::Percent, 3),
    known("nation.undernourishment", "Sous-alimentation", "part des habitants amaigris ou pire", Format::Percent, 3),
    known("nation.happiness", "Bonheur des adultes", "de −1 à +1 environ", Format::Ratio, 3),
    known("nation.tax_ratio", "Prélèvements", "impôts et TVA, en part du PIB", Format::Percent, 4),
    known("nation.budget_balance", "Solde public", "en part du PIB ; négatif : déficit", Format::Percent, 4),
    known("nation.public_debt_ratio", "Dette publique", "en part du PIB", Format::Percent, 4),
    known("State.debt", "Dette de l'État", "envers la banque centrale", Format::Money, 4),
    known("State.treasury", "Trésorerie de l'État", "", Format::Money, 4),
    known("nation.companies", "Entreprises ouvertes", "", Format::Count, 5),
    known("nation.private_companies", "Entreprises privées", "ouvertes", Format::Count, 5),
    known("founded", "Entreprises fondées", "depuis la ligne précédente", Format::Count, 5),
    known("closed", "Entreprises fermées", "depuis la ligne précédente", Format::Count, 5),
    known("abandoned", "Entreprises abandonnées", "par un propriétaire qu'elles ne payaient plus", Format::Count, 5),
    known("taken_over", "Entreprises reprises", "depuis la ligne précédente", Format::Count, 5),
    known("merged", "Entreprises absorbées", "par une entreprise publique", Format::Count, 5),
    known("nationalized", "Entreprises nationalisées", "gardées ouvertes, publiques, par une loi", Format::Count, 5),
    known("nation.firm_creation_rate", "Taux de création", "entreprises fondées / ouvertes", Format::Percent, 5),
    known("nation.firm_failure_rate", "Taux de défaillance", "abandons et défauts / entreprises ouvertes", Format::Percent, 5),
    known("nation.wheat_stock_days", "Stock de blé", "en jours de consommation", Format::Days, 5),
];

/// One simulation, read from its CSV file.
struct Run {
    /// The law file, read from the file name
    group: String,
    /// The seed, read from the file name ("" if it has none)
    seed: String,
    columns: Vec<String>,
    /// One row a line of the file; None where a value is not a finite number
    rows: Vec<Vec<Option<f64>>>,
}

impl Run {
    fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column == name)
    }

    /// The time of each row, in years: the `day` column / 365, or else the row's number.
    fn times(&self) -> Vec<f64> {
        match self.column("day") {
            Some(day) => self
                .rows
                .iter()
                .enumerate()
                .map(|(i, row)| row[day].map_or((i + 1) as f64, |day| day / 365.0))
                .collect(),
            None => (1..=self.rows.len()).map(|i| i as f64).collect(),
        }
    }

    /// The last value of a column, if the run has it.
    fn last(&self, name: &str) -> Option<f64> {
        let column = self.column(name)?;
        self.rows.last()?.get(column).copied().flatten()
    }

    /// Dead out: its population ends at 0.
    fn died_out(&self) -> bool {
        self.last("nation.population") == Some(0.0)
    }
}

fn main() {
    let mut output = "rapport.html".to_string();
    let mut paths = Vec::new();
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "-o" {
            output = arguments
                .next()
                .unwrap_or_else(|| fail("-o needs a file name"));
        } else {
            paths.push(argument);
        }
    }
    if paths.is_empty() {
        fail("usage: rapport [-o rapport.html] <log CSV files>, e.g. logs/annuel_default_*.csv");
    }

    let mut runs = Vec::new();
    for path in &paths {
        match read_run(path) {
            Ok(run) => runs.push(run),
            Err(error) => fail(&format!("{path}: {error}")),
        }
    }
    shorten_group_names(&mut runs);
    let groups = groups(&runs);
    if groups.len() > MAX_GROUPS {
        fail(&format!(
            "{} law files: the report compares at most {MAX_GROUPS}",
            groups.len()
        ));
    }

    let page = PAGE.replacen(DATA_MARK, &report_json(&runs, &groups), 1);
    if let Err(error) = fs::write(&output, page) {
        fail(&format!("{output}: {error}"));
    }
    println!(
        "{output}: {} simulations, {} law files ({})",
        runs.len(),
        groups.len(),
        groups.join(", ")
    );
}

/// Prints the mistake and stops the program.
fn fail(message: &str) -> ! {
    eprintln!("{message}");
    process::exit(1);
}

/// Reads one CSV log: its first line names the columns, every other line is a row.
fn read_run(path: &str) -> Result<Run, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let columns = split_csv(lines.next().ok_or("the file is empty")?);
    // A value that is not a finite number (NaN: nothing to measure that year) is missing
    let rows: Vec<Vec<Option<f64>>> = lines
        .map(|line| {
            split_csv(line)
                .iter()
                .map(|value| value.parse().ok().filter(|value: &f64| value.is_finite()))
                .collect()
        })
        .collect();
    if rows.iter().any(|row| row.len() != columns.len()) {
        return Err("a line does not have as many values as there are columns".to_string());
    }
    let (group, seed) = name_parts(path);
    Ok(Run {
        group,
        seed,
        columns,
        rows,
    })
}

/// The fields of one CSV line. A field in quotes may hold commas, and "" for a quote.
fn split_csv(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// The group and the seed of a log, from its file name: `annuel_default_42.csv` gives
/// `annuel_default` and `42`. A name that does not end with a number is a group alone.
fn name_parts(path: &str) -> (String, String) {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(path)
        .to_string();
    match stem.rsplit_once('_') {
        Some((group, seed)) if !seed.is_empty() && seed.chars().all(|c| c.is_ascii_digit()) => {
            (group.to_string(), seed.to_string())
        }
        _ => (stem, String::new()),
    }
}

/// When every group starts with the same log name (`annuel_`), the law files alone name
/// them: `default`, `sans_dividende`.
fn shorten_group_names(runs: &mut [Run]) {
    let prefix = |group: &str| group.split_once('_').map(|(log, _)| format!("{log}_"));
    let Some(common) = runs.first().and_then(|run| prefix(&run.group)) else {
        return;
    };
    if runs
        .iter()
        .all(|run| prefix(&run.group).as_deref() == Some(common.as_str()))
    {
        for run in runs {
            run.group = run.group[common.len()..].to_string();
        }
    }
}

/// The groups, in the order of their first simulation on the command line.
fn groups(runs: &[Run]) -> Vec<String> {
    let mut groups: Vec<String> = Vec::new();
    for run in runs {
        if !groups.contains(&run.group) {
            groups.push(run.group.clone());
        }
    }
    groups
}

/// The median of these numbers, None if there are none.
fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let middle = values.len() / 2;
    Some(if values.len() % 2 == 1 {
        values[middle]
    } else {
        (values[middle - 1] + values[middle]) / 2.0
    })
}

/// The times of all the runs, merged and sorted, thinned out to `MAX_POINTS` at most
/// (the last one always kept).
fn time_grid(runs: &[Run]) -> Vec<f64> {
    let mut times: Vec<f64> = runs.iter().flat_map(|run| run.times()).collect();
    times.sort_by(|a, b| a.total_cmp(b));
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let step = times.len().div_ceil(MAX_POINTS).max(1);
    let last = times.last().copied();
    let mut grid: Vec<f64> = times.into_iter().step_by(step).collect();
    if let Some(last) = last {
        if grid.last() != Some(&last) {
            grid.push(last);
        }
    }
    grid
}

/// The values of one column of a run at each time of the grid: the value of its last row
/// at or before that time. None before its first row and after its last one: a nation
/// that died out mid-year writes its last row on that day, and the others keep their
/// values of the year then, so that the median does not fall to its zero.
fn values_on_grid(run: &Run, column: &str, grid: &[f64]) -> Vec<Option<f64>> {
    let Some(column) = run.column(column) else {
        return vec![None; grid.len()];
    };
    let times = run.times();
    let last = times.last().copied().unwrap_or(f64::NEG_INFINITY);
    grid.iter()
        .map(|&time| {
            if time > last + 1e-6 {
                return None;
            }
            times
                .iter()
                .rposition(|&t| t <= time + 1e-6)
                .and_then(|row| run.rows[row][column])
        })
        .collect()
}

/// The data of the page, as JSON: the groups, a few headline figures for each, one row
/// a simulation, and the charts, theme by theme.
fn report_json(runs: &[Run], groups: &[String]) -> String {
    let grid = time_grid(runs);

    // The columns, the known ones in the report's order, then the others
    let mut columns: Vec<&str> = KNOWN
        .iter()
        .map(|known| known.column)
        .filter(|column| runs.iter().any(|run| run.column(column).is_some()))
        .collect();
    for run in runs {
        for column in &run.columns {
            let column = column.as_str();
            if column != "year" && column != "day" && !columns.contains(&column) {
                columns.push(column);
            }
        }
    }

    let mut themes: Vec<Vec<String>> = vec![Vec::new(); THEMES.len()];
    for column in columns {
        let known = KNOWN.iter().find(|known| known.column == column);
        let (title, about, format, theme) = match known {
            Some(known) => (known.title, known.about, known.format, known.theme),
            None => (column, "", Format::Ratio, OTHER_THEME),
        };
        let series: Vec<String> = groups
            .iter()
            .map(|group| {
                let members: Vec<&Run> = runs.iter().filter(|run| &run.group == group).collect();
                let lines: Vec<Vec<Option<f64>>> = members
                    .iter()
                    .map(|run| values_on_grid(run, column, &grid))
                    .collect();
                let at =
                    |i: usize| -> Vec<f64> { lines.iter().filter_map(|line| line[i]).collect() };
                let medians: Vec<Option<f64>> = (0..grid.len()).map(|i| median(at(i))).collect();
                let lows: Vec<Option<f64>> = (0..grid.len())
                    .map(|i| at(i).into_iter().reduce(f64::min))
                    .collect();
                let highs: Vec<Option<f64>> = (0..grid.len())
                    .map(|i| at(i).into_iter().reduce(f64::max))
                    .collect();
                let seeds: Vec<String> = members
                    .iter()
                    .zip(&lines)
                    .map(|(run, line)| {
                        format!(
                            "{{\"seed\":{},\"values\":{}}}",
                            json_text(&run.seed),
                            json_numbers(line)
                        )
                    })
                    .collect();
                format!(
                    "{{\"median\":{},\"low\":{},\"high\":{},\"seeds\":[{}]}}",
                    json_numbers(&medians),
                    json_numbers(&lows),
                    json_numbers(&highs),
                    seeds.join(",")
                )
            })
            .collect();
        themes[theme].push(format!(
            "{{\"column\":{},\"title\":{},\"about\":{},\"format\":\"{}\",\"series\":[{}]}}",
            json_text(column),
            json_text(title),
            json_text(about),
            format.name(),
            series.join(",")
        ));
    }
    let themes: Vec<String> = THEMES
        .iter()
        .zip(&themes)
        .filter(|(_, charts)| !charts.is_empty())
        .map(|(name, charts)| {
            format!(
                "{{\"name\":{},\"charts\":[{}]}}",
                json_text(name),
                charts.join(",")
            )
        })
        .collect();

    let group_list: Vec<String> = groups.iter().map(|group| group_json(group, runs)).collect();
    let run_list: Vec<String> = runs.iter().map(run_json).collect();
    let grid: Vec<Option<f64>> = grid.into_iter().map(Some).collect();
    format!(
        "{{\"times\":{},\"groups\":[{}],\"runs\":[{}],\"themes\":[{}]}}",
        json_numbers(&grid),
        group_list.join(","),
        run_list.join(","),
        themes.join(",")
    )
}

/// A group's headline figures: how many of its simulations died out, and the medians at
/// the end of those that did not.
fn group_json(group: &str, runs: &[Run]) -> String {
    let members: Vec<&Run> = runs.iter().filter(|run| run.group == group).collect();
    let survivors: Vec<&&Run> = members.iter().filter(|run| !run.died_out()).collect();
    let died_out = members.len() - survivors.len();
    let end = |column: &str| {
        median(
            survivors
                .iter()
                .filter_map(|run| run.last(column))
                .collect(),
        )
    };
    format!(
        "{{\"name\":{},\"runs\":{},\"diedOut\":{},\"population\":{},\"gdpBreads\":{},\"lifeExpectancy\":{},\"unemployment\":{},\"gini\":{}}}",
        json_text(group),
        members.len(),
        died_out,
        json_number(end("nation.population")),
        json_number(end("nation.gdp_per_capita_breads")),
        json_number(end("nation.life_expectancy")),
        json_number(end("nation.unemployment_rate")),
        json_number(end("nation.gini_income"))
    )
}

/// One simulation in the table: its group, its seed, how long it ran, and its last values.
fn run_json(run: &Run) -> String {
    let last_year = run.times().last().copied().unwrap_or(0.0);
    format!(
        "{{\"group\":{},\"seed\":{},\"years\":{},\"diedOut\":{},\"population\":{},\"gdpBreads\":{},\"inflation\":{},\"unemployment\":{},\"lifeExpectancy\":{},\"gini\":{}}}",
        json_text(&run.group),
        json_text(&run.seed),
        json_number(Some(last_year)),
        run.died_out(),
        json_number(run.last("nation.population")),
        json_number(run.last("nation.gdp_per_capita_breads")),
        json_number(run.last("nation.inflation")),
        json_number(run.last("nation.unemployment_rate")),
        json_number(run.last("nation.life_expectancy")),
        json_number(run.last("nation.gini_income"))
    )
}

/// A number for JSON, with 4 decimals at most; null for nothing.
fn json_number(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() => {
            let text = format!("{value:.4}");
            let text = text.trim_end_matches('0').trim_end_matches('.');
            if text == "-0" { "0" } else { text }.to_string()
        }
        _ => "null".to_string(),
    }
}

fn json_numbers(values: &[Option<f64>]) -> String {
    let values: Vec<String> = values.iter().map(|&value| json_number(value)).collect();
    format!("[{}]", values.join(","))
}

/// A text for JSON, safe inside the page's script: quotes, backslashes, control
/// characters and `<` are escaped.
fn json_text(text: &str) -> String {
    let mut json = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '<' => json.push_str("\\u003c"),
            c if (c as u32) < 0x20 => json.push_str(&format!("\\u{:04x}", c as u32)),
            c => json.push(c),
        }
    }
    json.push('"');
    json
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(group: &str, seed: &str, rows: &[[f64; 2]]) -> Run {
        Run {
            group: group.to_string(),
            seed: seed.to_string(),
            columns: vec!["day".to_string(), "nation.population".to_string()],
            rows: rows
                .iter()
                .map(|row| row.iter().map(|&value| Some(value)).collect())
                .collect(),
        }
    }

    #[test]
    fn a_log_file_name_gives_the_law_file_and_the_seed() {
        assert_eq!(
            name_parts("logs/annuel_sans_dividende_42.csv"),
            ("annuel_sans_dividende".to_string(), "42".to_string())
        );
        assert_eq!(
            name_parts("essai.csv"),
            ("essai".to_string(), String::new())
        );
    }

    #[test]
    fn the_common_log_name_is_left_out_of_the_groups() {
        let mut runs = vec![
            run("annuel_default", "1", &[]),
            run("annuel_sans_dividende", "1", &[]),
        ];
        shorten_group_names(&mut runs);
        assert_eq!(groups(&runs), vec!["default", "sans_dividende"]);
    }

    #[test]
    fn a_csv_line_may_quote_a_name_with_a_comma() {
        assert_eq!(
            split_csv("year,\"law.aide, \"\"urgente\"\"\",3"),
            vec!["year", "law.aide, \"urgente\"", "3"]
        );
    }

    #[test]
    fn a_dead_nation_stops_early_and_the_median_takes_the_others() {
        let runs = vec![
            run("a", "1", &[[365.0, 60.0], [730.0, 70.0], [1095.0, 80.0]]),
            run("a", "2", &[[365.0, 60.0], [730.0, 0.0]]),
            run("a", "3", &[[365.0, 62.0], [730.0, 90.0], [1095.0, 100.0]]),
        ];
        let grid = time_grid(&runs);
        assert_eq!(grid, vec![1.0, 2.0, 3.0]);
        assert_eq!(
            values_on_grid(&runs[1], "nation.population", &grid),
            vec![Some(60.0), Some(0.0), None]
        );
        assert!(runs[1].died_out());
        assert!(!runs[0].died_out());
        assert_eq!(median(vec![70.0, 0.0, 90.0]), Some(70.0));
        assert_eq!(median(vec![80.0, 100.0]), Some(90.0));
    }

    #[test]
    fn a_nation_that_dies_in_the_middle_of_a_year_does_not_drag_the_median_to_zero() {
        let runs = vec![
            run("a", "1", &[[365.0, 60.0], [730.0, 70.0]]),
            run("a", "2", &[[365.0, 60.0], [584.0, 0.0]]), // dies on day 584
            run("a", "3", &[[365.0, 62.0], [730.0, 90.0]]),
        ];
        let grid = time_grid(&runs);
        assert_eq!(grid, vec![1.0, 1.6, 2.0]);

        // Until its next row, a run keeps its last value; after its last row, it has none
        let lines: Vec<Vec<Option<f64>>> = runs
            .iter()
            .map(|run| values_on_grid(run, "nation.population", &grid))
            .collect();
        assert_eq!(lines[0], vec![Some(60.0), Some(60.0), Some(70.0)]);
        assert_eq!(lines[1], vec![Some(60.0), Some(0.0), None]);
        let at_death: Vec<f64> = lines.iter().filter_map(|line| line[1]).collect();
        assert_eq!(median(at_death), Some(60.0));
    }

    #[test]
    fn a_long_log_is_thinned_out_but_keeps_its_last_point() {
        let rows: Vec<[f64; 2]> = (1..=3_000).map(|day| [day as f64, 1.0]).collect();
        let grid = time_grid(&[run("a", "1", &rows)]);
        assert!(grid.len() <= MAX_POINTS + 1);
        assert_eq!(grid.last(), Some(&(3_000.0 / 365.0)));
    }

    #[test]
    fn a_value_that_is_not_a_number_is_missing() {
        let path = env::temp_dir().join(format!("rapport_test_{}_7.csv", process::id()));
        fs::write(&path, "year,day,nation.union_age\n1,365,NaN\n2,730,24.5\n").unwrap();
        let run = read_run(path.to_str().unwrap()).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(run.rows[0][2], None);
        assert_eq!(run.rows[1][2], Some(24.5));
        assert_eq!(run.seed, "7");
    }

    #[test]
    fn texts_are_safe_inside_the_page() {
        assert_eq!(json_text("a\"b</script>"), "\"a\\\"b\\u003c/script>\"");
        assert_eq!(json_number(Some(0.25)), "0.25");
        assert_eq!(json_number(Some(f64::NAN)), "null");
        assert_eq!(json_number(None), "null");
    }

    #[test]
    fn the_page_has_one_place_for_the_data() {
        assert_eq!(PAGE.matches(DATA_MARK).count(), 1);
    }
}
