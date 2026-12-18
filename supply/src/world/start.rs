//! The nation on day 0: its first citizens and its production chain.

use rand::{Rng, rngs::StdRng};

use super::economy::{
    BEER, BRAN, BREAD, Company, FIREWOOD, FLOUR, Factory, LOANS, LOGS, Recipe, SALT, WATER, WHEAT,
    YEAST,
};
use super::genome::GeneRng;
use super::nation::Nation;
use super::people::Gender;

/// A mill: 100 kg of wheat give about 78 kg of white flour, the rest is bran, which it
/// sells apart (to the pig farms).
fn mill(name: &str) -> Factory {
    Factory {
        name: name.to_string(),
        recipes: vec![Recipe {
            inputs: vec![(WHEAT, 500.0)],
            outputs: vec![(FLOUR, 390.0), (BRAN, 100.0)],
            labor: 1.0, // one miller grinds 500 kg a day
            days: 1,
            season: None,
        }],
    }
}

/// A bakery. Sourdough: the baker keeps back a piece of each dough as starter for the
/// next one, so the yeast feeds itself and even grows a little.
fn bakery(name: &str) -> Factory {
    Factory {
        name: name.to_string(),
        recipes: vec![Recipe {
            inputs: vec![(FLOUR, 1.0), (WATER, 0.65), (SALT, 0.020), (YEAST, 0.015)],
            outputs: vec![(BREAD, 3.0), (YEAST, 0.020)],
            labor: 0.03, // one baker makes 100 breads a day (the bakery makes small batches all day)
            days: 1,
            season: None,
        }],
    }
}

/// An inn, which brews the beer it serves: about 4 L of wheat beer for a kilo of wheat,
/// in brews of 20 L that ferment for a week. Brewing takes a worker-day for 200 L, and
/// serving one for 10 L: the work of a brew, 2.1 worker-days, is spread over its 7 days.
fn inn() -> Factory {
    Factory {
        name: "inn".to_string(),
        recipes: vec![Recipe {
            inputs: vec![(WHEAT, 5.0), (WATER, 25.0)],
            outputs: vec![(BEER, 20.0)],
            labor: 2.1,
            days: 7,
            season: None,
        }],
    }
}

/// The production chains: well and salt works, farm -> two mills -> two bakeries,
/// farm -> inn, woodcutter -> sawmill, and the bank.
/// Labour figures (worker-days per batch) are guesses, except the farm:
/// about 80 worker-days per hectare of wheat before machines.
/// A worker is hired for a whole day, so most batches are one day of work.
/// The plans and stocks of day 0 are sized for `people` citizens.
fn create_companies(people: usize) -> Vec<Company> {
    let people = people as f64;
    let well = Factory {
        name: "well".to_string(),
        recipes: vec![Recipe {
            inputs: vec![],
            outputs: vec![(WATER, 2000.0)],
            labor: 1.0, // one worker draws 2000 L a day
            days: 1,
            season: None,
        }],
    };

    let salt_works = Factory {
        name: "salt works".to_string(),
        recipes: vec![Recipe {
            inputs: vec![],
            outputs: vec![(SALT, 100.0)],
            labor: 1.0, // one worker gathers 100 kg a day
            days: 1,
            season: None,
        }],
    };

    // 1 batch = 1 hectare: 130 kg of seed give about 515 kg of wheat
    // (medieval yields, 4 grains for 1). Sown in October, harvested in July.
    let farm = Factory {
        name: "farm".to_string(),
        recipes: vec![Recipe {
            inputs: vec![(WHEAT, 130.0)],
            outputs: vec![(WHEAT, 515.0)],
            labor: 80.0,
            days: 280,
            season: Some((273, 303)), // October
        }],
    };

    // A woodcutter fells and cuts about a stère (500 kg) of logs a day, with axe and saw.
    // Real woodcutters felled in winter and the wood dried a year or two: not simulated.
    let woodcutter = Factory {
        name: "woodcutter".to_string(),
        recipes: vec![Recipe {
            inputs: vec![],
            outputs: vec![(LOGS, 500.0)],
            labor: 1.0,
            days: 1,
            season: None,
        }],
    };

    // One worker saws and splits a tonne of logs a day into firewood; the sawdust is lost
    let sawmill = Factory {
        name: "sawmill".to_string(),
        recipes: vec![Recipe {
            inputs: vec![(LOGS, 1000.0)],
            outputs: vec![(FIREWOOD, 950.0)],
            labor: 1.0,
            days: 1,
            season: None,
        }],
    };

    // The bank lends to the other companies the money it borrows from the central bank.
    // It makes no goods: its banker runs it.
    let bank = Factory {
        name: "bank".to_string(),
        recipes: vec![Recipe {
            inputs: vec![],
            outputs: vec![(LOANS, 1.0)],
            labor: 1.0,
            days: 1,
            season: None,
        }],
    };

    // Starting prices, daily output and stocks, per citizen. Two mills and two bakeries
    // compete: each starts with half of the work.
    let well = Company::new(well, 0.01, 0.75 * people);
    let salt_works = Company::new(salt_works, 0.40, 0.01 * people);
    let mut farm = Company::new(farm, 0.30, 0.6 * people);
    farm.land = farm.recipe().land_for(0.6 * people);
    farm.inventory.add(WHEAT, 500.0 * people); // enough until the first harvest, plus seed
    let mut mills = Vec::new();
    for name in ["mill A", "mill B"] {
        let mut company = Company::new(mill(name), 0.60, 0.25 * people);
        company.byproduct_market.price = 0.10; // a third of the price of wheat
        company.inventory.add(WHEAT, 500.0);
        company.inventory.add(FLOUR, 1.25 * people);
        mills.push(company);
    }
    let mut bakeries = Vec::new();
    for name in ["bakery A", "bakery B"] {
        let mut company = Company::new(bakery(name), 1.0, 0.55 * people);
        company.inventory.add(FLOUR, 0.75 * people);
        company.inventory.add(WATER, 0.5 * people);
        company.inventory.add(SALT, 0.025 * people);
        company.inventory.add(YEAST, 0.025 * people); // the first sourdough starter
        bakeries.push(company);
    }
    // The inn starts by brewing 20 L a day, with a week of beer in its cellar while the
    // first brews ferment
    let mut inn = Company::new(inn(), 0.5, 20.0);
    inn.inventory.add(BEER, 140.0);
    inn.inventory.add(WHEAT, 5.0);
    inn.inventory.add(WATER, 25.0);
    let mut woodcutter = Company::new(woodcutter, 0.01, 0.0);
    // The sawmill expects one household for about one citizen in winter (15 kg a day
    // each). The year starts on the 1st of January: it holds the wood for the end of
    // this winter.
    let mut sawmill = Company::new(sawmill, 0.02, 15.0 * people);
    sawmill.inventory.add(FIREWOOD, 1_500.0 * people);
    sawmill.inventory.add(LOGS, 1_000.0);
    // Nothing to make before spring: they wait for the first real orders
    woodcutter.planned_output = 0.0;
    sawmill.planned_output = 0.0;

    let bank = Company::new(bank, 0.0, 0.0);

    let mut companies = vec![well, salt_works, farm];
    companies.extend(mills);
    companies.extend(bakeries);
    companies.extend([inn, woodcutter, sawmill, bank]);
    // The goods of day 0 are valued at their price: they cost what they sell for
    for company in &mut companies {
        company.stock_cost = company.inventory.get(company.output()) * company.price;
        company.cost_price = company.price;
    }
    companies
}

/// A small nation of young adults, with its companies. The genes draw from `gene_rng`,
/// the rest from `rng`.
pub fn create_nation(start_citizens: usize, rng: &mut StdRng, gene_rng: GeneRng) -> Nation {
    let mut nation = Nation::new(1, "Nation");
    nation.gene_rng = gene_rng;
    nation.add_citizen(25, Gender::Male);
    nation.add_citizen(25, Gender::Female);
    while nation.citizens.len() < start_citizens {
        let age = 16 + rng.random_range(0..20);
        let gender = Gender::random(rng);
        nation.add_citizen(age, gender);
    }
    nation.companies = create_companies(start_citizens);
    nation.accounts.inventories_at_start = nation.inventory_value();
    nation
}
