//! Rust Supply: a small nation that grows wheat, mills flour and bakes bread.
//!
//! The world is simulated in `world`. The laws of the nation are read from a YAML
//! file and applied by `law`.
//!
//! Usage: cargo run --release -- [law file] [seed] [log file]
//!        (by default: laws/default.yaml, seed 42 and no log)
//!
//! A log file (see `logs.rs`) makes the simulation write a CSV file as it runs.

// Nested `if`s are kept on purpose: they read more easily than long chained conditions.
#![allow(clippy::collapsible_if)]

mod calendar;
mod law;
mod logs;
mod world;

use std::{env, fs, process};

use rand::{SeedableRng, rngs::StdRng};

use calendar::{DAYS_PER_YEAR, Day};
use law::Legislation;
use logs::{Log, LogPlan};
use world::{BREAD, FIREWOOD, FLOUR, GeneRng, Nation, Rates, Report, Trait, WHEAT, item};

// Settings of the simulation
const YEARS: Day = 100;
/// Every company has at least one employee: eleven companies need a nation of some size
const START_CITIZENS: usize = 60;
/// Yearly interest rate of the central bank, for the bank and the State (0.02 = 2 %)
const CENTRAL_BANK_RATE: f64 = 0.02;
/// Yearly interest rate of the bank, for the other companies, the first year. Then the
/// bank's rates follow what lending costs it (see world/finance.rs).
const BANK_RATE: f64 = 0.05;

fn main() {
    // The law file and the seed can be given on the command line
    let arguments: Vec<String> = env::args().collect();
    let law_file = arguments
        .get(1)
        .cloned()
        .unwrap_or("laws/default.yaml".to_string());
    let seed: u64 = arguments
        .get(2)
        .and_then(|text| text.parse().ok())
        .unwrap_or(42); // same seed = same history

    let legislation = match Legislation::load(&law_file) {
        Ok(legislation) => legislation,
        Err(error) => fail(&error),
    };

    println!("Welcome to the Rust Supply !");
    println!("Laws from {law_file}:");
    if legislation.laws.is_empty() {
        println!("  (none)");
    }
    for law in &legislation.laws {
        println!("  - {}", law.summary());
        if let Some(description) = &law.description {
            println!("      {description}");
        }
    }

    println!(
        "Interest rates: central bank {:.1} %, bank {:.1} % a year at first",
        CENTRAL_BANK_RATE * 100.0,
        BANK_RATE * 100.0
    );

    // The genes draw from their own generator: adding genes changes no other random event
    let mut rng = StdRng::seed_from_u64(seed);
    let mut nation = world::create_nation(START_CITIZENS, &mut rng, GeneRng::new(seed));
    nation.rates = Rates {
        central_bank: CENTRAL_BANK_RATE,
        bank: BANK_RATE,
        founding: BANK_RATE,
    };
    let money_at_start = nation.total_money();
    let genes_at_start = Trait::ALL.map(|t| nation.trait_average(t));
    let mut law_totals = vec![0.0; legislation.laws.len()];

    // What to write in a CSV file, and how often (optional)
    let mut log = arguments
        .get(3)
        .map(|log_file| open_log(log_file, &law_file, seed, &nation, &legislation));

    println!(
        "\nYear | Pop | Births | Deaths | Starved | Cold | Workers | Wage | Bread | Flour | Wheat |  Wood | Evenings | Firms | Treasury |  Money |   Debt |  Loans"
    );
    let mut year = Report::default();
    let mut run = Report::default();

    for day in 0..YEARS * DAYS_PER_YEAR {
        nation.day = day;
        let mut today = Report::default();
        nation.run_day(&legislation, &mut rng, &mut today);
        year.add(&today);
        run.add(&today);

        if let Some(log) = &mut log {
            if let Err(error) = log.record(&nation, &today) {
                fail(&format!("{}: {error}", log.path.display()));
            }
        }

        // Yearly report
        if (day + 1) % DAYS_PER_YEAR == 0 {
            print_year(&nation, &year, (day + 1) / DAYS_PER_YEAR);
            add_up(&mut law_totals, &year.law_payments);
            year = Report::default();
        }

        if nation.citizens.is_empty() {
            println!("\nThe nation has died out on day {day}.");
            break;
        }
    }
    add_up(&mut law_totals, &year.law_payments); // a year cut short

    println!("\nCompanies at the end:");
    for (c, company) in nation.companies.iter().enumerate() {
        if company.closed {
            continue;
        }
        if company.is_bank() {
            println!(
                "  {:<10} {} workers, offers {:.2}, lends at {:.1} % a year ({:.1} % to found), owes the central bank {:.0}, money {:.0}",
                company.factory.name,
                nation.workers_of(c),
                company.wage,
                nation.rates.bank * 100.0,
                nation.rates.founding * 100.0,
                company.debt,
                company.bank_account.balance
            );
            continue;
        }
        let item = item(company.output());
        let owner = match company.owner {
            Some(id) => format!(", owned by citizen {id}"),
            None => String::new(),
        };
        println!(
            "  {:<10} {} workers, offers {:.2}, price {:.3} per {}, stock {:.0} {} of {}, money {:.0}, debt {:.0}{owner}",
            company.factory.name,
            nation.workers_of(c),
            company.wage,
            company.price,
            item.unit,
            company.inventory.get(item.id),
            item.unit,
            item.name,
            company.bank_account.balance,
            company.debt
        );
    }
    println!(
        "Founded by citizens: {} companies, {} closed for good. Owners who left theirs: {}; companies taken over: {}, merged into a public company: {}, nationalized: {}",
        run.founded, run.closed, run.abandoned, run.taken_over, run.merged, run.nationalized
    );

    let population = nation.citizens.len();
    if population > 0 {
        let children = nation
            .citizens
            .iter()
            .filter(|c| !c.is_adult(nation.day))
            .count();
        let average_age = nation
            .citizens
            .iter()
            .map(|c| c.age(nation.day))
            .sum::<u32>() as f64
            / population as f64;
        println!("\nPopulation: {population} ({children} children), average age {average_age:.1}");
        println!(
            "Happiness of the adults: {:+.2} on average",
            nation.adults_happiness(|_| true)
        );
        println!("Genes, average of each trait from -1 to +1:");
        for (t, at_start) in Trait::ALL.iter().zip(&genes_at_start) {
            println!(
                "  {:<10} {:+.2} at the start, {:+.2} at the end",
                t.name(),
                at_start,
                nation.trait_average(*t)
            );
        }
    }
    // Money only appears when the central bank lends, and disappears when it is paid back
    println!(
        "Money: {:.2} at the start, {:.2} at the end ({:.2} lent by the central bank, {:.2} paid back to it)",
        money_at_start,
        nation.total_money(),
        nation.money_created,
        nation.money_destroyed
    );
    println!(
        "Debts at the end: State {:.0}, companies {:.0} to the bank",
        nation.state_debt,
        nation.loans()
    );
    println!(
        "Bankruptcies: {} (debts wiped out: {:.0})",
        nation.bankruptcies, nation.debts_written_off
    );

    if !legislation.laws.is_empty() {
        println!("\nMoney moved by each law (-: the law sets limits, it pays nothing itself):");
        for (law, total) in legislation.laws.iter().zip(&law_totals) {
            if law.moves_money() {
                println!("  {:<28} {:>12.0}", law.name, total);
            } else {
                println!("  {:<28} {:>12}", law.name, "-");
            }
        }
    }

    if let Some(log) = &mut log {
        match log.finish(&nation) {
            Ok(()) => println!("\nLog: {} lines in {}", log.lines, log.path.display()),
            Err(error) => fail(&format!("{}: {error}", log.path.display())),
        }
    }
}

/// Reads the log file and creates its CSV file. Stops the program on a mistake.
fn open_log(
    log_file: &str,
    law_file: &str,
    seed: u64,
    nation: &Nation,
    legislation: &Legislation,
) -> Log {
    let companies: Vec<String> = nation
        .companies
        .iter()
        .map(|company| company.factory.name.clone())
        .collect();
    let laws: Vec<String> = legislation
        .laws
        .iter()
        .map(|law| law.name.clone())
        .collect();
    let plan = fs::read_to_string(log_file)
        .map_err(|error| error.to_string())
        .and_then(|text| LogPlan::read(&text, &companies, &laws));
    let plan = match plan {
        Ok(plan) => plan,
        Err(error) => fail(&format!("{log_file}: {error}")),
    };
    for warning in &plan.warnings {
        println!("Warning, {log_file}: {warning}");
    }

    let path = logs::csv_path(log_file, law_file, seed);
    println!("Log every {}: {}", plan.every.name(), path.display());
    match Log::create(plan, path.clone()) {
        Ok(log) => log,
        Err(error) => fail(&format!("{}: {error}", path.display())),
    }
}

/// Prints the mistake and stops the program.
fn fail(message: &str) -> ! {
    eprintln!("{message}");
    process::exit(1);
}

/// One line of the yearly table.
fn print_year(nation: &Nation, report: &Report, year: Day) {
    let prices = nation.prices();
    println!(
        "{:>4} | {:>3} | {:>6} | {:>6} | {:>7} | {:>4} | {:>7} | {:>4.2} | {:>5.2} | {:>5.2} | {:>5.2} | {:>5.3} | {:>8.1} | {:>5} | {:>8.0} | {:>6.0} | {:>6.0} | {:>6.0}",
        year,
        nation.citizens.len(),
        report.births,
        report.deaths,
        report.starved,
        report.cold,
        nation.workers(),
        nation.average_wage(),
        prices.get(&BREAD).copied().unwrap_or(0.0),
        prices.get(&FLOUR).copied().unwrap_or(0.0),
        prices.get(&WHEAT).copied().unwrap_or(0.0),
        prices.get(&FIREWOOD).copied().unwrap_or(0.0),
        f64::from(report.evenings) / DAYS_PER_YEAR as f64, // evenings out, a day
        nation.open_companies(),
        nation.treasury.balance,
        nation.total_money(),
        nation.state_debt,
        nation.loans()
    );
}

/// Adds this year's amounts to the totals.
fn add_up(totals: &mut [f64], amounts: &[f64]) {
    for (total, amount) in totals.iter_mut().zip(amounts) {
        *total += amount;
    }
}
