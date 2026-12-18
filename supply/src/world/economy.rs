//! Goods, recipes, factories and companies: how things are made, priced and sold.
//! Everything here is the behaviour of companies, not law.

use std::collections::HashMap;

use super::finance::Loan;
use crate::calendar::{
    DAYS_PER_YEAR, Day, WINTER_LENGTH, days_until_winter_ends, is_winter, winter_days_ahead,
};

// Item ids
pub const WATER: u32 = 1;
pub const FLOUR: u32 = 2;
pub const BREAD: u32 = 3;
pub const SALT: u32 = 4;
pub const YEAST: u32 = 5;
pub const WHEAT: u32 = 6;
pub const BRAN: u32 = 7;
pub const LOGS: u32 = 8;
pub const FIREWOOD: u32 = 9;
pub const LOANS: u32 = 10; // what the bank "makes": it sells no goods
pub const BEER: u32 = 11;
pub const PORK: u32 = 12;
pub const CHARCUTERIE: u32 = 13;

pub struct Item {
    pub id: u32,
    pub name: &'static str,
    pub unit: &'static str,
}

/// Every item of the simulation.
pub static ITEMS: [Item; 13] = [
    Item {
        id: WATER,
        name: "water",
        unit: "L",
    },
    Item {
        id: FLOUR,
        name: "flour",
        unit: "kg",
    },
    Item {
        id: BREAD,
        name: "bread",
        unit: "piece",
    },
    Item {
        id: SALT,
        name: "salt",
        unit: "kg",
    },
    Item {
        id: YEAST,
        name: "yeast",
        unit: "kg",
    },
    Item {
        id: WHEAT,
        name: "wheat",
        unit: "kg",
    },
    Item {
        id: BRAN,
        name: "bran",
        unit: "kg",
    },
    Item {
        id: LOGS,
        name: "logs",
        unit: "kg",
    },
    Item {
        id: FIREWOOD,
        name: "firewood",
        unit: "kg",
    },
    Item {
        id: LOANS,
        name: "loans",
        unit: "money",
    },
    Item {
        id: BEER,
        name: "beer",
        unit: "L",
    },
    Item {
        id: PORK,
        name: "pork",
        unit: "kg",
    },
    Item {
        id: CHARCUTERIE,
        name: "charcuterie",
        unit: "kg",
    },
];

/// The item with this id.
pub fn item(id: u32) -> &'static Item {
    ITEMS
        .iter()
        .find(|item| item.id == id)
        .expect("unknown item id")
}

/// The item with this name, if there is one.
pub fn item_named(name: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.name == name)
}

// Market settings
pub const DEMAND_SMOOTHING: f64 = 0.3; // weight of today in the smoothed demand
pub const SEASONAL_DEMAND_SMOOTHING: f64 = 0.01; // the farm looks at about the last 100 days
pub const CARRY_OVER_DAYS: f64 = 90.0; // a farm expects three months of wheat left when the new harvest comes
pub const LAND_MARGIN: f64 = 1.25; // a farm's land feeds a quarter more than its first customers
pub const STOCK_MARGIN: f64 = 1.1; // make 10 % more than the expected demand
pub const STOCK_DAYS: f64 = 7.0; // goods that keep: aim for a week of stock
pub const INPUT_STOCK_DAYS: f64 = 3.0; // companies keep 3 days of inputs
pub const PRICE_UP: f64 = 1.05; // buyers turned away and we could not make more
pub const PRICE_UP_TO_COSTS: f64 = 1.01; // sales do not cover the day's costs: 1 % a day, up to them
pub const COST_DAYS: f64 = 30.0; // sales are watched over about a month (a year if seasonal)
pub const PRICE_DOWN_UNSOLD: f64 = 0.97; // too much left in the evening, a week in a row
pub const UNSOLD_DAYS: u32 = 7; // one bad day is not a trend: a week of goods left over lowers the price
pub const PRICE_DOWN_REFUSED: f64 = 0.99; // some customers found it too expensive
pub const PRICE_PROBE_UP: f64 = 1.01; // nobody refused: try a slightly higher price (as in Primer's video)
pub const PRICE_DOWN_COMPETITION: f64 = 0.99; // with rivals: 1 % a day towards its costs, to win customers
pub const MIN_MARGIN: f64 = 1.2; // floor price = unit cost + 20 % (covers waste and gives a profit)

// Company money and wages
pub const COMPANY_START_MONEY: f64 = 500.0;
pub const START_WAGE: f64 = 1.0;
pub const WAGE_UP: f64 = 1.02; // a job seeker turned down an open job: it paid too little
pub const WAGE_DOWN: f64 = 0.995; // people are still looking for work
pub const RESERVE_DAYS: f64 = 60.0; // a company keeps the cost of 60 days of sales; the rest is spare money

// By-products (the mill's bran): their price follows the buyers, a month at a time
pub const BYPRODUCT_DAYS: Day = 30;
pub const BYPRODUCT_PRICE_UP: f64 = 1.03; // the buyers took all that was made
pub const BYPRODUCT_PRICE_DOWN: f64 = 0.97; // some piled up

#[derive(Debug, Default)]
pub struct BankAccount {
    pub balance: f64,
}

impl BankAccount {
    pub fn new() -> BankAccount {
        BankAccount { balance: 100.0 }
    }
}

/// Bread does not keep: what is not sold by the evening is thrown away.
pub fn spoils_overnight(item: u32) -> bool {
    item == BREAD
}

/// Citizens refuse bread, beer and charcuterie when they find them too expensive, so the
/// baker, the innkeeper and the charcutier can try a higher price while nobody refuses.
/// Firewood is bought at any price in winter, and the other goods by companies: their
/// prices only follow costs and stocks.
pub fn price_is_probed(item: u32) -> bool {
    item == BREAD || item == BEER || item == CHARCUTERIE
}

/// Firewood is only bought in winter: it must be stocked before.
pub fn needed_in_winter(item: u32) -> bool {
    item == FIREWOOD
}

#[derive(Clone, Default)]
pub struct Recipe {
    pub inputs: Vec<(u32, f64)>,
    pub outputs: Vec<(u32, f64)>,
    /// Work needed for one batch, in worker-days
    pub labor: f64,
    /// Days from start to finish (1 = ready the same evening)
    pub days: Day,
    /// First and last day of the year when a batch can start (e.g. sowing). None = any day.
    pub season: Option<(Day, Day)>,
}

impl Recipe {
    pub fn main_output(&self) -> u32 {
        self.outputs[0].0
    }

    /// How much of an item one batch uses (0 if none).
    pub fn input_qty(&self, item: u32) -> f64 {
        for (id, qty) in &self.inputs {
            if *id == item {
                return *qty;
            }
        }
        0.0
    }

    /// What the recipe makes besides its main output and does not use again, sold apart:
    /// the mill's bran, but not the baker's sourdough. None if there is none.
    pub fn byproduct(&self) -> Option<u32> {
        self.outputs[1..]
            .iter()
            .map(|&(item, _)| item)
            .find(|&item| self.inputs.iter().all(|&(input, _)| input != item))
    }

    /// Main output of one batch, minus what the batch itself uses of it (the seed for wheat).
    pub fn net_output(&self) -> f64 {
        self.outputs[0].1 - self.input_qty(self.main_output())
    }

    /// Workers kept busy each day by one batch in progress.
    pub fn workers_per_batch(&self) -> f64 {
        self.labor / self.days.max(1) as f64
    }

    /// Hectares of a new farm: what feeds its customers of the day for a year, seed
    /// taken back, and a quarter more (`LAND_MARGIN`). One batch is one hectare.
    pub fn land_for(&self, daily_demand: f64) -> u32 {
        let hectares = daily_demand * DAYS_PER_YEAR as f64 / self.net_output() * LAND_MARGIN;
        hectares.ceil().max(1.0) as u32
    }

    pub fn in_season(&self, today: Day) -> bool {
        match self.season {
            None => true,
            Some((first, last)) => {
                let day_of_year = today.rem_euclid(DAYS_PER_YEAR);
                first <= day_of_year && day_of_year <= last
            }
        }
    }

    /// Days until the season opens (0 if it is open today).
    pub fn days_until_season(&self, today: Day) -> Day {
        match self.season {
            Some((first, _)) if !self.in_season(today) => {
                (first - today.rem_euclid(DAYS_PER_YEAR)).rem_euclid(DAYS_PER_YEAR)
            }
            _ => 0,
        }
    }

    /// Cost of one unit of the main output: the inputs bought from others, plus the wages.
    /// Inputs the recipe makes itself (seed, sourdough) cost nothing.
    pub fn unit_cost(&self, prices: &HashMap<u32, f64>, wage: f64) -> f64 {
        let mut batch_cost = self.labor * wage;
        for (id, qty) in &self.inputs {
            let made_here = self.outputs.iter().any(|(output, _)| output == id);
            if !made_here {
                batch_cost += qty * prices.get(id).unwrap_or(&0.0);
            }
        }
        batch_cost / self.net_output()
    }
}

#[derive(Debug, Default)]
pub struct Inventory {
    pub stock: HashMap<u32, f64>,
}

impl Inventory {
    pub fn add(&mut self, id: u32, qty: f64) {
        *self.stock.entry(id).or_insert(0.0) += qty;
    }

    pub fn get(&self, id: u32) -> f64 {
        *self.stock.get(&id).unwrap_or(&0.0)
    }
}

pub struct Factory {
    pub name: String,
    pub recipes: Vec<Recipe>,
}

#[allow(dead_code)] // produce, produce_qty and produce_maximum are not used by the companies yet
impl Factory {
    pub fn produce(&self, recipe: &Recipe, inv: &mut Inventory) -> Result<(), String> {
        self.consume_inputs(recipe, inv)?;
        self.add_outputs(recipe, inv);
        Ok(())
    }

    /// Takes the inputs of one batch out of the stock. Fails if one is missing.
    pub fn consume_inputs(&self, recipe: &Recipe, inv: &mut Inventory) -> Result<(), String> {
        // Check inputs is in stock with enough quantity
        // substract inputs
        for (id, qty) in &recipe.inputs {
            if inv.get(*id) < *qty {
                return Err(format!("{}: Too low stock for item {}", self.name, id));
            }
        }
        for (id, qty) in &recipe.inputs {
            *inv.stock.get_mut(id).unwrap() -= *qty;
        }
        Ok(())
    }

    /// Puts the outputs of one batch in stock.
    pub fn add_outputs(&self, recipe: &Recipe, inv: &mut Inventory) {
        for (id, qty) in &recipe.outputs {
            inv.add(*id, *qty);
        }
    }

    pub fn produce_qty(
        &self,
        recipe: &Recipe,
        inv: &mut Inventory,
        output_qty: f64,
    ) -> Result<(), String> {
        let (_out_id, per_batch) = recipe.outputs[0];

        // Nombre de batchs nécessaires pour atteindre output_qty
        let batches = (output_qty / per_batch).ceil() as u32;

        // Check if we can produce the desired qty (pour TOUS les batchs)
        for (id, qty) in &recipe.inputs {
            if inv.get(*id) < *qty * batches as f64 {
                return Err(format!("{}: Too low stock for item {}", self.name, id));
            }
        }

        // Produce the desired quantity calling produce() function
        for _ in 0..batches {
            self.produce(recipe, inv)?;
        }

        Ok(())
    }

    /// Produces as much as the stock allows and returns the quantity produced
    /// (in output units, not in batches).
    pub fn produce_maximum(&self, recipe: &Recipe, inv: &mut Inventory) -> Result<f64, String> {
        if recipe.inputs.is_empty() {
            return Err(format!(
                "{}: Recipe has no inputs, capacity is unlimited",
                self.name
            ));
        }

        // Number of whole batches the scarcest input allows
        let mut max_batches = f64::INFINITY;
        for (id, qty) in &recipe.inputs {
            let batches_by_item = (inv.get(*id) / *qty).floor();
            if batches_by_item < max_batches {
                max_batches = batches_by_item;
            }
        }

        // Convert batches to output quantity
        let (_out_id, per_batch) = recipe.outputs[0];
        let max_qty = max_batches * per_batch;
        println!(
            "\n{}: Production capacity for recipe is {}",
            self.name, max_qty
        );

        self.produce_qty(recipe, inv, max_qty)?;
        Ok(max_qty)
    }

    pub fn can_produce(&self, recipe: &Recipe, inv: &Inventory) -> f64 {
        let mut max_batches = f64::INFINITY;
        for (id, qty) in &recipe.inputs {
            let batches_by_item = (inv.get(*id) / *qty).floor();
            if batches_by_item < max_batches {
                max_batches = batches_by_item;
            }
        }

        // Convert batches to output quantity
        let (_out_id, per_batch) = recipe.outputs[0];
        max_batches * per_batch
    }
}

/// The market of a company's by-product (see `Recipe::byproduct`), like the mill's bran.
/// What the goods cost is all on the main output: the by-product costs nothing to make,
/// and its price only follows the buyers (see `Company::adjust_byproduct_price`).
#[derive(Debug, Default)]
pub struct Byproduct {
    pub price: f64,
    /// Sold today, and since the last time its price moved
    pub sold_today: f64,
    pub sold_since_check: f64,
    /// Its stock the last time its price moved
    pub stock_at_check: f64,
}

/// A company runs a factory: it hires workers, buys inputs, produces and sells.
/// It makes one product, with the first recipe of its factory, and may sell a by-product.
pub struct Company {
    pub factory: Factory,
    pub inventory: Inventory,
    pub bank_account: BankAccount,
    /// Selling price of the main output
    pub price: f64,
    /// Daily wage offered to newcomers, who sign for it (see `Citizen::contract_wage`).
    /// An owner who works in the company pays it to themselves.
    pub wage: f64,
    /// Main output planned per day
    pub planned_output: f64,
    /// Demand smoothed over the past days
    pub demand_ema: f64,
    /// Quantity asked today by buyers who accepted the price, served or not
    pub last_demand: f64,
    /// Quantity sold today
    pub last_sold: f64,
    /// Citizens who left today because the price was too high for them
    pub last_refused: u32,
    /// Finish day of each batch in progress
    pub batches_in_progress: Vec<Day>,
    /// True if today we could not start every batch we wanted (workers, inputs or season)
    pub held_back: bool,
    /// Cost of one unit of output, worked out every evening (0 before the first evening)
    pub unit_cost: f64,
    /// What the company owes: to the bank, or for the bank, to the central bank
    pub debt: f64,
    /// The loans that make up its debt, each paid back day by day (none for the bank,
    /// which owes the central bank)
    pub loans: Vec<Loan>,
    /// A loan it could not pay back even ten years after taking it: it fails
    pub defaulted: bool,
    /// What its sales bring in each day, over about a month (see `watch_days`): the bank
    /// lends on it
    pub revenue_ema: f64,
    /// What it paid for work not yet turned into goods: wages, interest and inputs, and
    /// for a farm the seed it sowed. It goes into the goods when they are made.
    pub work_cost: f64,
    /// What its goods in stock cost to make: each unit keeps the cost of when it was made
    /// (a weighted average cost)
    pub stock_cost: f64,
    /// What a unit in stock cost to make: the price that covers what was paid for it.
    /// 0 until its first goods are made: no effect.
    pub cost_price: f64,
    /// Days in a row with too much left in the evening (see `adjust_market`)
    pub days_unsold: u32,
    /// The citizen who founded the company, or who inherited it or took it over. None
    /// for a public company, which belongs to the State, and for a private company whose
    /// owner left it or died without heir.
    pub owner: Option<u32>,
    /// The day a private company lost its owner: it waits for a buyer (see
    /// enterprise.rs). None while it has an owner, and for a public company.
    pub ownerless_since: Option<Day>,
    /// A private company that failed, that waited in vain for a buyer, or that merged
    /// into a public company. It stays in the list, so that the other companies keep
    /// their place, but it makes and sells nothing.
    pub closed: bool,
    /// Hectares of a farm, all sown every year (0 for a company without a season). It
    /// grows when the customers ask for more (see `clear_land`).
    pub land: u32,
    /// What it makes besides its main output and sells apart, if it does: the mill's bran
    pub byproduct_market: Byproduct,
    /// The day it was founded: day 0 for the companies of the start. A company taken over
    /// keeps it.
    pub founded: Day,
    /// What it earned since the first of January: what its sales brought in, by-product
    /// included, less what the goods it sold or threw away cost to make (wages, inputs,
    /// interest). Its stock and its work in progress keep their cost until then.
    pub profit: f64,
    /// What it owed its workers today, its owner included, paid or not
    pub wage_bill: f64,
}

impl Company {
    pub fn new(factory: Factory, price: f64, planned_output: f64) -> Company {
        Company {
            factory,
            inventory: Inventory::default(),
            bank_account: BankAccount {
                balance: COMPANY_START_MONEY,
            },
            price,
            wage: START_WAGE,
            planned_output,
            demand_ema: planned_output,
            last_demand: 0.0,
            last_sold: 0.0,
            last_refused: 0,
            batches_in_progress: Vec::new(),
            held_back: false,
            unit_cost: 0.0,
            debt: 0.0,
            loans: Vec::new(),
            defaulted: false,
            revenue_ema: price * planned_output,
            work_cost: 0.0,
            stock_cost: 0.0,
            cost_price: 0.0,
            days_unsold: 0,
            owner: None,
            ownerless_since: None,
            closed: false,
            land: 0,
            byproduct_market: Byproduct::default(),
            founded: 0,
            profit: 0.0,
            wage_bill: 0.0,
        }
    }

    pub fn recipe(&self) -> &Recipe {
        &self.factory.recipes[0]
    }

    pub fn output(&self) -> u32 {
        self.recipe().main_output()
    }

    /// The item it sells besides its main output, if any: the mill's bran.
    pub fn byproduct(&self) -> Option<u32> {
        self.recipe().byproduct()
    }

    /// Its price for an item it sells: its main output, or its by-product.
    pub fn price_of(&self, item: u32) -> f64 {
        if item == self.output() {
            self.price
        } else {
            self.byproduct_market.price
        }
    }

    /// What it can sell of an item: of its main output (see `for_sale`), or all of its
    /// by-product.
    pub fn for_sale_of(&self, item: u32) -> f64 {
        if item == self.output() {
            self.for_sale()
        } else {
            self.inventory.get(item)
        }
    }

    /// The bank lends money: it has a banker but makes and sells no goods.
    pub fn is_bank(&self) -> bool {
        self.output() == LOANS
    }

    /// A private company belongs to a citizen, or waits for a buyer; the others belong
    /// to the State.
    pub fn is_private(&self) -> bool {
        self.owner.is_some() || self.ownerless_since.is_some()
    }

    /// What the company is worth to a buyer: its money, and what its goods and its work
    /// in progress cost to make, less its debts. Negative when it owes more.
    pub fn net_value(&self) -> f64 {
        self.bank_account.balance + self.stock_cost + self.work_cost - self.debt
    }

    /// The instalments of all its loans due on that day.
    pub fn instalments(&self, day: Day) -> f64 {
        self.loans.iter().map(|loan| loan.instalment(day)).sum()
    }

    /// A day of interest on all its loans, each at its own rate.
    pub fn interest_per_day(&self) -> f64 {
        let yearly: f64 = self.loans.iter().map(|loan| loan.left * loan.rate).sum();
        yearly / DAYS_PER_YEAR as f64
    }

    /// Batches to start today. A farm sows all its land in its season, whatever its
    /// stock: one batch is one hectare.
    pub fn batches_wanted(&self, today: Day) -> u32 {
        let recipe = self.recipe();
        if !recipe.in_season(today) {
            0
        } else if recipe.season.is_some() {
            self.land
                .saturating_sub(self.batches_in_progress.len() as u32)
        } else {
            (self.planned_output / recipe.net_output()).ceil().max(0.0) as u32
        }
    }

    /// Workers needed today: for the batches in progress and the ones we want to start.
    /// Every company keeps at least one person, who runs it and sells. A closed company
    /// needs nobody.
    pub fn workers_needed(&self, today: Day) -> usize {
        if self.closed {
            return 0;
        }
        // Only the batches we have the inputs for: a worker with nothing to work on
        // would only cost a wage
        let recipe = self.recipe();
        let by_inputs =
            (self.factory.can_produce(recipe, &self.inventory) / recipe.outputs[0].1).floor();
        let to_start = (self.batches_wanted(today) as f64).min(by_inputs);
        let batches = self.batches_in_progress.len() as f64 + to_start;
        let workers = (batches * recipe.workers_per_batch()).ceil() as usize;
        workers.max(1)
    }

    /// What its batches in progress will give each day, on average: their goods, net of
    /// the seed, shared over the days a batch takes, or over a year for a farm, whose
    /// harvest lasts until the next one.
    pub fn coming_per_day(&self) -> f64 {
        let recipe = self.recipe();
        let days = if recipe.season.is_some() {
            DAYS_PER_YEAR
        } else {
            recipe.days.max(1)
        };
        self.batches_in_progress.len() as f64 * recipe.net_output() / days as f64
    }

    /// What can be sold: the stock, minus the seed kept to sow all the land.
    /// While the wheat grows, nothing is kept: the coming harvest will give the seed.
    pub fn for_sale(&self) -> f64 {
        let stock = self.inventory.get(self.output());
        let mut seed = 0.0;
        if self.batches_in_progress.is_empty() {
            seed = self.recipe().input_qty(self.output()) * self.land as f64;
        }
        (stock - seed).max(0.0)
    }

    /// Money kept in the bank to pay the coming inputs and wages: the cost of 60 days
    /// of usual sales, and at least of one batch. Firewood is sold in winter but made
    /// all year: its maker keeps the cost of a whole winter of sales. A company pays at
    /// least one wage a day, so it always keeps at least that many days of one wage, and
    /// the wage until its goods are made if they take longer (300 days for a pig farm).
    /// The bank also borrows up to it for its own needs.
    pub fn cash_reserve(&self) -> f64 {
        let days = if needed_in_winter(self.output()) {
            WINTER_LENGTH as f64 * STOCK_MARGIN
        } else {
            RESERVE_DAYS
        };
        let quantity = (days * self.demand_ema).max(self.recipe().net_output());
        let wage_days = days.max(self.recipe().days as f64);
        (quantity * self.unit_cost).max(wage_days * self.wage)
    }

    /// Money beyond the cash reserve.
    pub fn spare_money(&self) -> f64 {
        (self.bank_account.balance - self.cash_reserve()).max(0.0)
    }

    /// Most a worker can be paid: what one worker-day brings in, after paying the inputs.
    pub fn max_wage(&self, prices: &HashMap<u32, f64>) -> f64 {
        let recipe = self.recipe();
        let inputs_cost = recipe.unit_cost(prices, 0.0) * recipe.net_output();
        (self.price * recipe.net_output() - inputs_cost) / recipe.labor
    }

    /// Resets the day's counters in the morning, and on the first of January the profit
    /// of the year.
    pub fn start_day(&mut self, today: Day) {
        self.last_demand = 0.0;
        self.last_sold = 0.0;
        self.last_refused = 0;
        self.byproduct_market.sold_today = 0.0;
        if today.rem_euclid(DAYS_PER_YEAR) == 0 {
            self.profit = 0.0;
        }
    }

    /// Starts as many of the wanted batches as the workers and the inputs allow.
    pub fn start_batches(&mut self, today: Day, workers: usize) {
        self.clear_land(today);
        let wanted = self.batches_wanted(today);
        let recipe = &self.factory.recipes[0];

        let busy_workers = self.batches_in_progress.len() as f64 * recipe.workers_per_batch();
        let by_workers = ((workers as f64 - busy_workers) / recipe.workers_per_batch()).floor();
        let by_inputs =
            (self.factory.can_produce(recipe, &self.inventory) / recipe.outputs[0].1).floor();
        let count = (wanted as f64).min(by_workers).min(by_inputs).max(0.0) as u32;

        // A farm sows its own wheat: the seed brings its cost into the new crop
        let output = recipe.main_output();
        let own_input = recipe.input_qty(output);

        let mut started = 0;
        while started < count {
            let stock = self.inventory.get(output);
            let seed_cost = if stock > 0.0 {
                self.stock_cost * (own_input / stock).min(1.0)
            } else {
                0.0
            };
            if self
                .factory
                .consume_inputs(recipe, &mut self.inventory)
                .is_err()
            {
                break;
            }
            self.stock_cost -= seed_cost;
            self.work_cost += seed_cost;
            self.batches_in_progress
                .push(today + recipe.days.max(1) - 1);
            started += 1;
        }
        self.held_back = started < wanted || !recipe.in_season(today);
    }

    /// When its season opens, a farm whose customers ask for more than its land gives
    /// clears the land they need, with a quarter more (`LAND_MARGIN`), as a new farm gets.
    /// Its demand counts the customers it turned away. It never gives land back.
    fn clear_land(&mut self, today: Day) {
        let Some((first, _)) = self.recipe().season else {
            return;
        };
        if today.rem_euclid(DAYS_PER_YEAR) == first {
            self.land = self.land.max(self.recipe().land_for(self.demand_ema));
        }
    }

    /// Batches whose time is up put their outputs in stock. They take their share of the
    /// work in progress as their cost, and the cost of a unit in stock becomes the
    /// average of the old goods and the new ones.
    pub fn finish_batches(&mut self, today: Day) {
        let recipe = &self.factory.recipes[0];
        let in_progress = self.batches_in_progress.len();
        let mut finished = 0;
        for finish_day in &self.batches_in_progress {
            if *finish_day <= today {
                self.factory.add_outputs(recipe, &mut self.inventory);
                finished += 1;
            }
        }
        self.batches_in_progress
            .retain(|finish_day| *finish_day > today);
        if finished == 0 {
            return;
        }
        let cost = self.work_cost * finished as f64 / in_progress as f64;
        self.work_cost -= cost;
        self.stock_cost += cost;
        let stock = self.inventory.get(self.output());
        if stock > 0.0 {
            self.cost_price = self.stock_cost / stock;
        }
    }

    /// A buyer asks for `wanted` units and pays at most `max_price` each.
    /// Returns the quantity sold. No tax: this is how companies buy from each other.
    pub fn sell(&mut self, wanted: f64, buyer: &mut BankAccount, max_price: f64) -> f64 {
        let mut no_tax = BankAccount::default(); // a tax of 0 puts nothing in it
        self.sell_taxed(wanted, buyer, max_price, 0.0, &mut no_tax)
    }

    /// A sale where the buyer also pays `tax` per unit, which goes to `state` (a VAT).
    /// The buyer compares the price with tax to `max_price`; the company keeps its price.
    pub fn sell_taxed(
        &mut self,
        wanted: f64,
        buyer: &mut BankAccount,
        max_price: f64,
        tax: f64,
        state: &mut BankAccount,
    ) -> f64 {
        let price_paid = self.price + tax;
        if price_paid > max_price {
            self.last_refused += 1; // too expensive for this buyer: a signal to lower the price
            return 0.0;
        }
        if buyer.balance < price_paid * wanted {
            return 0.0; // cannot pay at all: a slightly lower price would not help
        }

        // The buyer accepts the price: count them in the demand, even if we run out.
        // Otherwise the measured demand could never exceed what we make.
        self.last_demand += wanted;
        let sold = wanted.min(self.for_sale());
        let output = self.output();
        let cost = self.take_stock_cost(sold);
        self.profit += sold * self.price - cost;
        self.inventory.add(output, -sold);
        buyer.balance -= sold * price_paid;
        self.bank_account.balance += sold * self.price;
        state.balance += sold * tax;
        self.last_sold += sold;
        sold
    }

    /// Another company buys up to `wanted` units of the by-product. They take no cost with
    /// them: it is all on the main output. Returns the quantity sold.
    pub fn sell_byproduct(&mut self, wanted: f64, buyer: &mut BankAccount) -> f64 {
        let Some(item) = self.byproduct() else {
            return 0.0;
        };
        let price = self.byproduct_market.price;
        if buyer.balance < price * wanted {
            return 0.0;
        }
        let sold = wanted.min(self.inventory.get(item));
        self.inventory.add(item, -sold);
        buyer.balance -= sold * price;
        self.bank_account.balance += sold * price;
        self.profit += sold * price;
        self.byproduct_market.sold_today += sold;
        self.byproduct_market.sold_since_check += sold;
        sold
    }

    /// Days until the next harvest: the first batch in progress,
    /// or else the next season plus the growing time.
    pub fn days_until_harvest(&self, today: Day) -> Day {
        match self.batches_in_progress.iter().min() {
            Some(finish_day) => finish_day - today,
            None => self.recipe().days_until_season(today) + self.recipe().days,
        }
    }

    /// Stock we would like to have left in the evening.
    pub fn target_stock(&self, today: Day) -> f64 {
        if spoils_overnight(self.output()) {
            (STOCK_MARGIN - 1.0) * self.demand_ema // the small margin of bread
        } else if needed_in_winter(self.output()) {
            // Enough for the rest of this winter, or for all of the next one
            self.demand_ema * winter_days_ahead(today) as f64 * STOCK_MARGIN
        } else if self.recipe().season.is_some() {
            // Last until the harvest, with three months to spare when it comes: a farm
            // can only change its plan once a year
            self.demand_ema * (self.days_until_harvest(today) as f64 + CARRY_OVER_DAYS)
        } else {
            self.demand_ema * STOCK_DAYS
        }
    }

    /// Evening, before `adjust_market`: what the company paid out today (wages and
    /// interest) goes into the work in progress, and today's sales, by-product included,
    /// join its smoothed revenue. What it pays back of its loans is no cost: the money
    /// borrowed was counted when it was spent.
    pub fn count_costs(&mut self, paid_today: f64) {
        self.work_cost += paid_today;
        let days = self.watch_days();
        let byproduct = &self.byproduct_market;
        let sales = self.last_sold * self.price + byproduct.sold_today * byproduct.price;
        self.revenue_ema += (sales - self.revenue_ema) / days;
    }

    /// Takes `quantity` of its goods out of the stock (sold, sown, thrown away): they
    /// take their share of the stock's cost with them, and the cost of a unit stays the
    /// same. Call it before the goods leave the inventory. Returns their cost.
    pub fn take_stock_cost(&mut self, quantity: f64) -> f64 {
        let stock = self.inventory.get(self.output());
        if stock <= 0.0 {
            return 0.0;
        }
        let cost = self.stock_cost * (quantity / stock).min(1.0);
        self.stock_cost -= cost;
        cost
    }

    /// Days over which its sales are watched: about a month, and a year for a seasonal
    /// business, whose sales follow the seasons: firewood sells only in winter.
    pub fn watch_days(&self) -> f64 {
        if self.recipe().season.is_some() || needed_in_winter(self.output()) {
            DAYS_PER_YEAR as f64
        } else {
            COST_DAYS
        }
    }

    /// End of day: the company looks at its numbers, adjusts its price, then its plan.
    /// `left` is what was not sold today (thrown away for bread). `has_rivals`: other open
    /// companies make what it makes.
    pub fn adjust_market(&mut self, today: Day, left: f64, unit_cost: f64, has_rivals: bool) {
        self.unit_cost = unit_cost;
        let shortage = self.last_demand > self.last_sold;
        let seasonal = self.recipe().season.is_some();

        // Orders that could not be served come back the next day. The farm sows once
        // a year, so it looks at its orders over about 100 days. Buyers turned away count
        // too: a shortage must make it sow more, not less.
        if seasonal {
            self.demand_ema = SEASONAL_DEMAND_SMOOTHING * self.last_demand
                + (1.0 - SEASONAL_DEMAND_SMOOTHING) * self.demand_ema;
        } else if needed_in_winter(self.output()) && !is_winter(today) {
            // Nobody buys firewood in summer: remember the demand of last winter
        } else {
            self.demand_ema =
                DEMAND_SMOOTHING * self.last_demand + (1.0 - DEMAND_SMOOTHING) * self.demand_ema;
        }
        let target = self.target_stock(today);
        let one_batch = self.recipe().outputs[0].1; // batches cannot be split: allow one extra
        let unsold = left > 2.0 * target + one_batch;
        self.days_unsold = if unsold { self.days_unsold + 1 } else { 0 };

        // 1. Price. A price only goes up on a day with sales: with no customer,
        //    a higher price brings in nothing.
        let sold_today = self.last_sold > 0.0;
        if shortage && self.held_back && sold_today {
            self.price *= PRICE_UP; // we cannot make more: only the price can move
        } else if sold_today && self.price < self.cost_price {
            // Sales do not cover what it pays out: aim at the price that does, a step at a
            // time, never beyond. Never lower the price meanwhile.
            self.price = (self.price * PRICE_UP_TO_COSTS).min(self.cost_price);
        } else if unsold {
            // Too much left: the price holds, and only a week of it lowers the price
            if self.days_unsold >= UNSOLD_DAYS {
                self.price *= PRICE_DOWN_UNSOLD;
                self.days_unsold = 0;
            }
        } else if self.last_refused > 0 {
            self.price *= PRICE_DOWN_REFUSED;
        } else if has_rivals {
            // Competition: a company that turns nobody away lowers its price towards its
            // costs, to win the customers of its rivals
            if !shortage && self.price > unit_cost * MIN_MARGIN {
                self.price *= PRICE_DOWN_COMPETITION;
            }
        } else if price_is_probed(self.output()) && sold_today {
            // Alone in its trade, and nobody refused: maybe customers would accept a bit
            // more. This anchors the price to what citizens are willing to pay.
            self.price *= PRICE_PROBE_UP;
        }
        self.price = self.price.max(unit_cost * MIN_MARGIN);

        // 2. Plan for tomorrow
        self.planned_output = if spoils_overnight(self.output()) {
            // Bread starts from zero every morning
            self.demand_ema * STOCK_MARGIN
        } else if needed_in_winter(self.output()) {
            // Spread what is missing for the coming winter over the days left until it ends
            ((target - left) / days_until_winter_ends(today) as f64).max(0.0)
        } else if seasonal {
            // The harvest of all its land, seed taken back, as a daily output
            self.land as f64 * self.recipe().net_output() / DAYS_PER_YEAR as f64
        } else {
            // Make the demand, plus or minus what brings the stock back to target within a
            // week, or within the time a batch takes if longer. The goods still in the making
            // count: a batch that takes 300 days needs 300 days of demand in progress, on
            // top of the stock.
            let recipe = self.recipe();
            let days = recipe.days.max(1) as f64;
            let in_progress = self.batches_in_progress.len() as f64 * recipe.outputs[0].1;
            let wanted = target + self.demand_ema * (days - 1.0);
            (self.demand_ema + (wanted - left - in_progress) / STOCK_DAYS.max(days)).max(0.0)
        };
        self.adjust_byproduct_price(today);
    }

    /// The by-product costs nothing to make, and its price only follows the buyers: every
    /// 30 days, it rises by 3 % if they took all that was made meanwhile (its stock did
    /// not grow), and falls by 3 % if some piled up. Day by day, a buyer who gathers what
    /// a batch needs takes all there is, whatever the price: only the month tells.
    pub fn adjust_byproduct_price(&mut self, today: Day) {
        let Some(item) = self.byproduct() else {
            return;
        };
        if today % BYPRODUCT_DAYS != 0 {
            return;
        }
        let stock = self.inventory.get(item);
        let market = &mut self.byproduct_market;
        if stock > market.stock_at_check {
            market.price *= BYPRODUCT_PRICE_DOWN;
        } else if market.sold_since_check > 0.0 {
            market.price *= BYPRODUCT_PRICE_UP;
        }
        market.stock_at_check = stock;
        market.sold_since_check = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bread_recipe() -> Recipe {
        Recipe {
            inputs: vec![(WATER, 1.0), (FLOUR, 1.0)],
            outputs: vec![(BREAD, 1.0)],
            ..Default::default()
        }
    }

    fn bakery() -> Factory {
        Factory {
            name: "bakery".to_string(),
            recipes: vec![bread_recipe()],
        }
    }

    fn inventory(water: f64, flour: f64) -> Inventory {
        let mut inv = Inventory::default();
        inv.add(WATER, water);
        inv.add(FLOUR, flour);
        inv
    }

    /// Test company making bread from water and flour:
    /// price 1.0, wage 1.0, 5 breads a day planned, 1 worker-day per batch of 1 bread.
    fn bread_company() -> Company {
        let mut recipe = bread_recipe();
        recipe.labor = 1.0;
        recipe.days = 1;
        Company::new(
            Factory {
                name: "bakery".to_string(),
                recipes: vec![recipe],
            },
            1.0,
            5.0,
        )
    }

    /// Test farm: 1 batch of 100 seed gives 400, takes 10 days, 20 worker-days,
    /// can be sown on days 100 to 110 of the year.
    fn test_farm() -> Company {
        let recipe = Recipe {
            inputs: vec![(WHEAT, 100.0)],
            outputs: vec![(WHEAT, 400.0)],
            labor: 20.0,
            days: 10,
            season: Some((100, 110)),
        };
        Company::new(
            Factory {
                name: "farm".to_string(),
                recipes: vec![recipe],
            },
            1.0,
            1.0,
        )
    }

    // ---------- Inventory ----------

    #[test]
    fn get_unknown_item_returns_zero() {
        let inv = Inventory::default();
        assert_eq!(inv.get(42), 0.0);
    }

    #[test]
    fn add_new_item_sets_quantity() {
        let mut inv = Inventory::default();
        inv.add(WATER, 5.0);
        assert_eq!(inv.get(WATER), 5.0);
    }

    #[test]
    fn add_existing_item_accumulates() {
        let mut inv = Inventory::default();
        inv.add(WATER, 5.0);
        inv.add(WATER, 2.5);
        assert_eq!(inv.get(WATER), 7.5);
    }

    #[test]
    fn add_does_not_affect_other_items() {
        let mut inv = Inventory::default();
        inv.add(WATER, 5.0);
        assert_eq!(inv.get(FLOUR), 0.0);
    }

    // ---------- Factory::produce ----------

    #[test]
    fn produce_consumes_inputs_and_adds_outputs() {
        let factory = bakery();
        let mut inv = inventory(10.0, 50.0);

        assert!(factory.produce(&factory.recipes[0], &mut inv).is_ok());

        assert_eq!(inv.get(WATER), 9.0);
        assert_eq!(inv.get(FLOUR), 49.0);
        assert_eq!(inv.get(BREAD), 1.0);
    }

    #[test]
    fn produce_with_exact_stock_succeeds() {
        let factory = bakery();
        let mut inv = inventory(1.0, 1.0);

        assert!(factory.produce(&factory.recipes[0], &mut inv).is_ok());

        assert_eq!(inv.get(WATER), 0.0);
        assert_eq!(inv.get(FLOUR), 0.0);
        assert_eq!(inv.get(BREAD), 1.0);
    }

    #[test]
    fn produce_fails_when_stock_too_low_and_leaves_inventory_unchanged() {
        let factory = bakery();
        // Enough water, not enough flour: water must NOT be consumed.
        let mut inv = inventory(10.0, 0.5);

        let result = factory.produce(&factory.recipes[0], &mut inv);

        assert!(result.is_err());
        assert_eq!(inv.get(WATER), 10.0);
        assert_eq!(inv.get(FLOUR), 0.5);
        assert_eq!(inv.get(BREAD), 0.0);
    }

    #[test]
    fn produce_fails_when_input_is_missing() {
        let factory = bakery();
        let mut inv = Inventory::default();
        inv.add(WATER, 10.0);

        assert!(factory.produce(&factory.recipes[0], &mut inv).is_err());
    }

    #[test]
    fn produce_error_message_names_factory_and_item() {
        let factory = bakery();
        let mut inv = inventory(10.0, 0.0);

        let err = factory.produce(&factory.recipes[0], &mut inv).unwrap_err();

        assert_eq!(err, "bakery: Too low stock for item 2");
    }

    #[test]
    fn produce_handles_multiple_outputs_and_quantities() {
        let factory = bakery();
        let recipe = Recipe {
            inputs: vec![(WATER, 2.0)],
            outputs: vec![(BREAD, 3.0), (FLOUR, 0.5)],
            ..Default::default()
        };
        let mut inv = inventory(5.0, 0.0);

        assert!(factory.produce(&recipe, &mut inv).is_ok());

        assert_eq!(inv.get(WATER), 3.0);
        assert_eq!(inv.get(BREAD), 3.0);
        assert_eq!(inv.get(FLOUR), 0.5);
    }

    #[test]
    fn produce_repeated_until_stock_runs_out() {
        let factory = bakery();
        let mut inv = inventory(2.0, 50.0);

        assert!(factory.produce(&factory.recipes[0], &mut inv).is_ok());
        assert!(factory.produce(&factory.recipes[0], &mut inv).is_ok());
        assert!(factory.produce(&factory.recipes[0], &mut inv).is_err());

        assert_eq!(inv.get(BREAD), 2.0);
        assert_eq!(inv.get(WATER), 0.0);
    }

    #[test]
    #[ignore = "bug: get_mut().unwrap() panique si un input de qty 0 n'est pas dans le stock"]
    fn produce_with_zero_qty_input_not_in_stock_does_not_panic() {
        let factory = bakery();
        let recipe = Recipe {
            inputs: vec![(WATER, 0.0)],
            outputs: vec![(BREAD, 1.0)],
            ..Default::default()
        };
        let mut inv = Inventory::default();

        assert!(factory.produce(&recipe, &mut inv).is_ok());
        assert_eq!(inv.get(BREAD), 1.0);
    }

    // ---------- Factory::produce_qty ----------

    #[test]
    fn produce_qty_fails_when_stock_too_low_and_leaves_inventory_unchanged() {
        let factory = bakery();
        let mut inv = inventory(5.0, 50.0);

        let result = factory.produce_qty(&factory.recipes[0], &mut inv, 9.0);

        assert!(result.is_err());
        assert_eq!(inv.get(WATER), 5.0);
        assert_eq!(inv.get(FLOUR), 50.0);
        assert_eq!(inv.get(BREAD), 0.0);
    }

    #[test]
    fn produce_qty_produces_requested_quantity() {
        let factory = bakery();
        let mut inv = inventory(10.0, 50.0);

        assert!(
            factory
                .produce_qty(&factory.recipes[0], &mut inv, 9.0)
                .is_ok()
        );

        assert_eq!(inv.get(WATER), 1.0);
        assert_eq!(inv.get(FLOUR), 41.0);
        assert_eq!(inv.get(BREAD), 9.0);
    }

    #[test]
    fn produce_qty_with_exact_stock_succeeds() {
        let factory = bakery();
        let mut inv = inventory(3.0, 3.0);

        assert!(
            factory
                .produce_qty(&factory.recipes[0], &mut inv, 3.0)
                .is_ok()
        );

        assert_eq!(inv.get(WATER), 0.0);
        assert_eq!(inv.get(FLOUR), 0.0);
        assert_eq!(inv.get(BREAD), 3.0);
    }

    #[test]
    fn produce_qty_zero_changes_nothing() {
        let factory = bakery();
        let mut inv = inventory(10.0, 50.0);

        assert!(
            factory
                .produce_qty(&factory.recipes[0], &mut inv, 0.0)
                .is_ok()
        );

        assert_eq!(inv.get(WATER), 10.0);
        assert_eq!(inv.get(FLOUR), 50.0);
        assert_eq!(inv.get(BREAD), 0.0);
    }

    // ---------- Factory::produce_maximum ----------

    #[test]
    fn produce_maximum_with_empty_stock_returns_zero() {
        let factory = bakery();
        let mut inv = Inventory::default();

        assert_eq!(
            factory.produce_maximum(&factory.recipes[0], &mut inv),
            Ok(0.0)
        );
        assert_eq!(inv.get(BREAD), 0.0);
    }

    #[test]
    fn produce_maximum_is_limited_by_scarcest_input() {
        let factory = bakery();
        // Water is the bottleneck: 10 breads max.
        let mut inv = inventory(10.0, 50.0);

        assert_eq!(
            factory.produce_maximum(&factory.recipes[0], &mut inv),
            Ok(10.0)
        );

        assert_eq!(inv.get(WATER), 0.0);
        assert_eq!(inv.get(FLOUR), 40.0);
        assert_eq!(inv.get(BREAD), 10.0);
    }

    #[test]
    fn produce_maximum_with_fractional_capacity_produces_whole_batches() {
        let factory = bakery();
        // 3 L of water per bread, 10 L in stock: capacity 3.33 -> 3 breads.
        let recipe = Recipe {
            inputs: vec![(WATER, 3.0)],
            outputs: vec![(BREAD, 1.0)],
            ..Default::default()
        };
        let mut inv = inventory(10.0, 0.0);

        assert_eq!(factory.produce_maximum(&recipe, &mut inv), Ok(3.0));

        assert_eq!(inv.get(BREAD), 3.0);
        assert_eq!(inv.get(WATER), 1.0);
    }

    #[test]
    fn produce_maximum_with_several_outputs_per_batch() {
        let factory = bakery();
        // 1 L of water gives 2 breads, 10 L in stock: 10 batches -> 20 breads.
        let recipe = Recipe {
            inputs: vec![(WATER, 1.0)],
            outputs: vec![(BREAD, 2.0)],
            ..Default::default()
        };
        let mut inv = inventory(10.0, 0.0);

        assert_eq!(factory.produce_maximum(&recipe, &mut inv), Ok(20.0));

        assert_eq!(inv.get(BREAD), 20.0);
        assert_eq!(inv.get(WATER), 0.0);
    }

    #[test]
    fn produce_maximum_fails_for_recipe_without_inputs() {
        let factory = bakery();
        let recipe = Recipe {
            inputs: vec![],
            outputs: vec![(BREAD, 1.0)],
            ..Default::default()
        };
        let mut inv = Inventory::default();

        assert!(factory.produce_maximum(&recipe, &mut inv).is_err());
        assert_eq!(inv.get(BREAD), 0.0);
    }

    // ---------- Recipe ----------

    #[test]
    fn net_output_leaves_out_the_seed() {
        assert_eq!(test_farm().recipe().net_output(), 300.0);
        assert_eq!(bread_recipe().net_output(), 1.0);
    }

    #[test]
    fn unit_cost_counts_bought_inputs_and_wages_but_not_own_starter() {
        // 2 breads from 1 flour, 1 water and 0.1 starter (given back), 0.5 worker-day
        let recipe = Recipe {
            inputs: vec![(FLOUR, 1.0), (WATER, 1.0), (YEAST, 0.1)],
            outputs: vec![(BREAD, 2.0), (YEAST, 0.1)],
            labor: 0.5,
            ..Default::default()
        };
        let prices = HashMap::from([(FLOUR, 2.0), (WATER, 0.5), (YEAST, 100.0)]);

        // (2 + 0.5 + 0.5 × wage 3) / 2 breads = 2.0
        assert_eq!(recipe.unit_cost(&prices, 3.0), 2.0);
    }

    #[test]
    fn season_opens_once_a_year() {
        let recipe = test_farm().factory.recipes[0].clone();

        assert!(!recipe.in_season(99));
        assert!(recipe.in_season(100));
        assert!(recipe.in_season(110 + DAYS_PER_YEAR));
        assert_eq!(recipe.days_until_season(90), 10);
        assert_eq!(recipe.days_until_season(111), DAYS_PER_YEAR - 11);
    }

    // ---------- Company: selling ----------

    #[test]
    fn sell_transfers_goods_and_money() {
        let mut company = bread_company();
        company.inventory.add(BREAD, 2.0);
        let mut buyer = BankAccount { balance: 10.0 };

        assert_eq!(company.sell(1.0, &mut buyer, 2.0), 1.0);

        assert_eq!(company.inventory.get(BREAD), 1.0);
        assert_eq!(buyer.balance, 9.0);
        assert_eq!(company.bank_account.balance, COMPANY_START_MONEY + 1.0);
        assert_eq!(
            (company.last_demand, company.last_sold, company.last_refused),
            (1.0, 1.0, 0)
        );
    }

    #[test]
    fn a_taxed_sale_gives_the_tax_to_the_state() {
        let mut company = bread_company(); // price 1.0
        company.inventory.add(BREAD, 10.0);
        let mut buyer = BankAccount { balance: 10.0 };
        let mut state = BankAccount::default();

        assert_eq!(
            company.sell_taxed(2.0, &mut buyer, 2.0, 0.2, &mut state),
            2.0
        );
        assert!((buyer.balance - 7.6).abs() < 1e-9); // 2 × (1.0 + 0.2)
        assert_eq!(company.bank_account.balance, COMPANY_START_MONEY + 2.0);
        assert!((state.balance - 0.4).abs() < 1e-9);

        // With the tax, the price is above what this buyer accepts
        assert_eq!(
            company.sell_taxed(1.0, &mut buyer, 1.1, 0.2, &mut state),
            0.0
        );
        assert_eq!(company.last_refused, 1);
    }

    #[test]
    fn sell_refused_when_price_above_max_price() {
        let mut company = bread_company();
        company.inventory.add(BREAD, 2.0);
        let mut buyer = BankAccount { balance: 10.0 };

        assert_eq!(company.sell(1.0, &mut buyer, 0.5), 0.0);

        assert_eq!(buyer.balance, 10.0);
        assert_eq!((company.last_demand, company.last_refused), (0.0, 1));
    }

    #[test]
    fn sell_refused_when_buyer_cannot_afford() {
        let mut company = bread_company();
        company.inventory.add(BREAD, 2.0);
        let mut buyer = BankAccount { balance: 0.5 };

        assert_eq!(company.sell(1.0, &mut buyer, 5.0), 0.0);
        assert_eq!((company.last_demand, company.last_refused), (0.0, 0));
    }

    #[test]
    fn sell_counts_unmet_demand_when_out_of_stock() {
        let mut company = bread_company();
        let mut buyer = BankAccount { balance: 10.0 };

        assert_eq!(company.sell(1.0, &mut buyer, 2.0), 0.0);

        assert_eq!(buyer.balance, 10.0);
        assert_eq!((company.last_demand, company.last_sold), (1.0, 0.0));
    }

    #[test]
    fn farm_does_not_sell_its_seed() {
        let mut farm = test_farm();
        farm.land = 2; // 2 hectares, 100 kg of seed each
        farm.inventory.add(WHEAT, 250.0);
        let mut buyer = BankAccount { balance: 1000.0 };

        assert_eq!(farm.for_sale(), 50.0);
        assert_eq!(farm.sell(80.0, &mut buyer, f64::INFINITY), 50.0);
        assert_eq!(farm.inventory.get(WHEAT), 200.0);
    }

    // ---------- Company: production ----------

    #[test]
    fn workers_needed_follows_the_plan_and_the_inputs() {
        let mut company = bread_company(); // 5 breads a day, 1 worker-day each
        assert_eq!(company.workers_needed(0), 1); // nothing to bake with: only who runs it

        company.inventory = inventory(100.0, 100.0);
        assert_eq!(company.workers_needed(0), 5);

        company.inventory = inventory(100.0, 3.0); // flour for 3 breads only
        assert_eq!(company.workers_needed(0), 3);
    }

    #[test]
    fn production_is_limited_by_workers() {
        let mut company = bread_company();
        company.inventory = inventory(100.0, 100.0);

        company.start_batches(0, 2);
        company.finish_batches(0);

        assert_eq!(company.inventory.get(BREAD), 2.0);
        assert!(company.held_back);
    }

    #[test]
    fn production_is_limited_by_inputs() {
        let mut company = bread_company();
        company.inventory = inventory(100.0, 3.0);

        company.start_batches(0, 10);
        company.finish_batches(0);

        assert_eq!(company.inventory.get(BREAD), 3.0);
        assert!(company.held_back);
    }

    #[test]
    fn long_batch_is_ready_after_its_days() {
        let mut farm = test_farm();
        farm.inventory.add(WHEAT, 200.0);
        farm.land = 1; // one hectare to sow this season
        farm.demand_ema = 0.0; // and no customer to clear more for

        farm.start_batches(100, 10);
        assert_eq!(farm.inventory.get(WHEAT), 100.0); // seed is in the ground

        farm.finish_batches(108);
        assert_eq!(farm.inventory.get(WHEAT), 100.0);
        farm.finish_batches(109); // started on day 100, 10 days
        assert_eq!(farm.inventory.get(WHEAT), 500.0);
    }

    #[test]
    fn nothing_is_sown_out_of_season() {
        let mut farm = test_farm();
        farm.inventory.add(WHEAT, 1000.0);

        assert_eq!(farm.batches_wanted(50), 0);
        farm.start_batches(50, 10);

        assert!(farm.batches_in_progress.is_empty());
        assert!(farm.held_back);
    }

    // ---------- Company: price and plan ----------

    #[test]
    fn shortage_without_limit_raises_plan_not_price() {
        let mut company = bread_company();
        company.last_demand = 8.0;
        company.last_sold = 5.0;
        company.held_back = false;

        company.adjust_market(0, 0.0, 0.1, false);

        assert!(company.price < PRICE_UP); // at most the small probing step
        assert!(company.planned_output > 5.0);
    }

    #[test]
    fn a_company_below_its_costs_raises_its_price_by_one_percent_up_to_them() {
        let mut company = bread_company(); // sells at 1.0
        company.last_demand = 2.0;
        company.last_sold = 2.0;
        company.cost_price = 1.005; // its costs need half a percent more

        company.adjust_market(0, 10.0, 0.1, false); // bread left over: it would lower its price
        assert_eq!(company.price, 1.005); // up to its costs, never beyond

        company.cost_price = 2.0;
        company.adjust_market(1, 0.0, 0.1, false);
        assert!((company.price - 1.005 * PRICE_UP_TO_COSTS).abs() < 1e-12); // 1 % a day
    }

    #[test]
    fn without_sales_a_price_does_not_go_up() {
        let mut company = bread_company();
        company.cost_price = 2.0; // below its costs, but nobody bought anything today

        company.adjust_market(0, 0.0, 0.1, false);

        assert_eq!(company.price, 1.0);
    }

    #[test]
    fn goods_keep_the_cost_of_when_they_were_made() {
        let mut farm = test_farm(); // 400 kg a batch
        let mut buyer = BankAccount { balance: 10_000.0 };

        // 600 paid for two batches: 800 kg at 0.75
        farm.count_costs(600.0);
        farm.batches_in_progress = vec![5, 5];
        farm.finish_batches(5);
        assert!((farm.cost_price - 0.75).abs() < 1e-9);

        // Wheat left unsold keeps its cost: the price of a kilo does not go up
        farm.sell(100.0, &mut buyer, f64::INFINITY);
        assert!((farm.stock_cost - 700.0 * 0.75).abs() < 1e-9);
        assert!((farm.cost_price - 0.75).abs() < 1e-9);

        // A dearer harvest: 800 kg at 1.25 more. A kilo now costs the average of both
        farm.count_costs(1_000.0);
        farm.batches_in_progress = vec![20, 20];
        farm.finish_batches(20);
        assert!((farm.cost_price - (525.0 + 1_000.0) / 1_500.0).abs() < 1e-9);
    }

    #[test]
    fn a_farm_sows_its_own_wheat_at_what_it_cost() {
        let mut farm = test_farm(); // 100 kg of seed a hectare
        farm.land = 1;
        farm.demand_ema = 0.0; // no customer to clear more land for
        farm.inventory.add(WHEAT, 400.0);
        farm.stock_cost = 400.0; // a kilo cost 1

        farm.start_batches(100, 10);

        // The seed takes its cost with it, into the new crop
        assert!((farm.stock_cost - 300.0).abs() < 1e-9);
        assert!((farm.work_cost - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_shortage_it_cannot_make_up_raises_the_price_faster_than_its_costs() {
        let mut company = bread_company();
        company.last_demand = 8.0;
        company.last_sold = 5.0;
        company.held_back = true;
        company.cost_price = 2.0;

        company.adjust_market(0, 0.0, 0.1, false);

        assert_eq!(company.price, PRICE_UP);
    }

    #[test]
    fn shortage_when_held_back_raises_price() {
        let mut company = bread_company();
        company.last_demand = 8.0;
        company.last_sold = 5.0;
        company.held_back = true;

        company.adjust_market(0, 0.0, 0.1, false);

        assert!(company.price > 1.0);
    }

    #[test]
    fn a_week_of_goods_left_over_lowers_the_price() {
        let mut company = bread_company();
        for day in 0..UNSOLD_DAYS {
            company.last_demand = 2.0;
            company.last_sold = 2.0;
            company.adjust_market(day as Day, 3.0, 0.1, false);
            assert!(company.planned_output < 5.0); // the plan follows at once
            if day + 1 < UNSOLD_DAYS {
                assert_eq!(company.price, 1.0); // one bad day is not a trend
            }
        }
        assert!(company.price < 1.0);
    }

    #[test]
    fn refused_customers_lower_price() {
        let mut company = bread_company();
        company.last_demand = 5.0;
        company.last_sold = 5.0;
        company.last_refused = 3;

        company.adjust_market(0, 0.0, 0.1, false);

        assert!(company.price < 1.0);
    }

    #[test]
    fn bread_price_rises_a_little_when_nobody_refuses() {
        let mut company = bread_company();
        company.last_demand = 5.0;
        company.last_sold = 5.0;

        company.adjust_market(0, 0.0, 0.1, false);

        assert_eq!(company.price, PRICE_PROBE_UP);
    }

    #[test]
    fn a_company_with_rivals_lowers_its_price_towards_its_costs_instead_of_raising_it() {
        let mut company = bread_company(); // sells at 1.0
        company.last_sold = 5.0;

        // It turns customers away: its price holds
        company.last_demand = 6.0;
        company.adjust_market(0, 0.0, 0.1, true);
        assert_eq!(company.price, 1.0);

        // It serves everyone: 1 % lower, to win customers
        company.last_demand = 5.0;
        company.adjust_market(0, 0.0, 0.1, true);
        assert_eq!(company.price, PRICE_DOWN_COMPETITION);

        // Down to what a unit costs and a fifth, never below
        company.adjust_market(0, 0.0, 0.83, true);
        assert_eq!(company.price, 0.83 * MIN_MARGIN);
    }

    #[test]
    fn a_farm_sows_all_its_land_whatever_its_stock() {
        let mut farm = test_farm(); // sows from day 100 to day 110
        farm.land = 5;
        farm.inventory.add(WHEAT, 100_000.0); // years of wheat in stock

        assert_eq!(farm.batches_wanted(50), 0); // out of season
        assert_eq!(farm.batches_wanted(100), 5);
        farm.batches_in_progress = vec![109, 109];
        assert_eq!(farm.batches_wanted(101), 3); // the hectares not sown yet
    }

    #[test]
    fn a_farm_clears_the_land_its_customers_need_when_its_season_opens_and_keeps_it() {
        let mut farm = test_farm(); // sows from day 100 to day 110, 300 kg net a hectare
        farm.land = 10;
        farm.inventory.add(WHEAT, 100_000.0);
        farm.demand_ema = 30.0; // 46 hectares, with a quarter more

        farm.start_batches(99, 1_000); // not yet its season
        assert_eq!(farm.land, 10);
        farm.start_batches(100, 1_000);
        assert_eq!(farm.land, 46);
        assert_eq!(farm.batches_in_progress.len(), 46); // all of it sown

        // Its customers leave: the land stays
        farm.batches_in_progress.clear();
        farm.demand_ema = 1.0;
        farm.start_batches(100 + 365, 1_000);
        assert_eq!(farm.land, 46);
    }

    #[test]
    fn a_farm_has_the_land_to_feed_its_first_customers_and_a_quarter_more() {
        // 30 kg a day for a year is 10 950 kg: 36.5 hectares of 300 kg net, and a quarter more
        let farm = test_farm();
        assert_eq!(farm.recipe().land_for(30.0), 46);
    }

    #[test]
    fn buyers_turned_away_count_in_a_farms_demand() {
        let mut farm = test_farm();
        farm.demand_ema = 10.0;
        farm.last_demand = 30.0; // asked for 30, but nothing left to sell
        farm.last_sold = 0.0;

        farm.adjust_market(0, 0.0, 0.1, false);

        assert!(farm.demand_ema > 10.0);
    }

    #[test]
    fn price_never_goes_below_cost_floor() {
        let mut company = bread_company();

        // Nothing sold: the price drops, but not below unit cost + margin.
        company.adjust_market(0, 5.0, 0.99, false);

        assert!((company.price - 0.99 * MIN_MARGIN).abs() < 1e-12);
    }

    #[test]
    fn max_wage_is_what_a_worker_brings_in() {
        let company = bread_company(); // 1 bread per worker-day, sold 1.0
        let prices = HashMap::from([(WATER, 0.1), (FLOUR, 0.2)]);

        assert!((company.max_wage(&prices) - 0.7).abs() < 1e-12);
    }

    #[test]
    fn firewood_is_made_before_winter_and_its_cost_kept_aside() {
        let recipe = Recipe {
            inputs: vec![(LOGS, 1000.0)],
            outputs: vec![(FIREWOOD, 950.0)],
            labor: 1.0,
            days: 1,
            season: None,
        };
        let factory = Factory {
            name: "sawmill".to_string(),
            recipes: vec![recipe],
        };
        let mut sawmill = Company::new(factory, 0.02, 100.0); // 100 kg a day last winter

        sawmill.adjust_market(200, 0.0, 0.01, false); // a day of July, with an empty stock

        // The whole next winter, spread over the 254 days left until it ends
        let winter = 151.0 * 100.0 * STOCK_MARGIN;
        assert!((sawmill.planned_output - winter / 254.0).abs() < 1e-9);
        assert_eq!(sawmill.demand_ema, 100.0); // nobody bought in July: the memory stays
        assert!((sawmill.cash_reserve() - winter * 0.01).abs() < 1e-9);
    }

    /// Test mill: 500 kg of wheat give 390 kg of flour and 100 kg of bran, sold at 0.1.
    fn mill_company() -> Company {
        let recipe = Recipe {
            inputs: vec![(WHEAT, 500.0)],
            outputs: vec![(FLOUR, 390.0), (BRAN, 100.0)],
            labor: 1.0,
            days: 1,
            season: None,
        };
        let factory = Factory {
            name: "mill".to_string(),
            recipes: vec![recipe],
        };
        let mut mill = Company::new(factory, 0.6, 100.0);
        mill.byproduct_market.price = 0.1;
        mill
    }

    /// Test pig farm: a pig of 75 kg takes 300 days, 10 worker-days and nothing bought.
    fn pig_company() -> Company {
        let recipe = Recipe {
            outputs: vec![(PORK, 75.0)],
            labor: 10.0,
            days: 300,
            ..Default::default()
        };
        let factory = Factory {
            name: "pig farm".to_string(),
            recipes: vec![recipe],
        };
        Company::new(factory, 1.0, 3.0)
    }

    #[test]
    fn a_mill_sells_its_bran_apart_and_the_bran_takes_no_cost() {
        let mut mill = mill_company();
        mill.inventory.add(FLOUR, 390.0);
        mill.inventory.add(BRAN, 100.0);
        mill.stock_cost = 195.0; // the flour cost 0.5 a kilo, the bran nothing
        let mut buyer = BankAccount { balance: 100.0 };

        assert_eq!(mill.byproduct(), Some(BRAN));
        assert_eq!(mill.sell_byproduct(60.0, &mut buyer), 60.0);

        assert!((buyer.balance - 94.0).abs() < 1e-9);
        assert!((mill.bank_account.balance - (COMPANY_START_MONEY + 6.0)).abs() < 1e-9);
        assert_eq!(mill.stock_cost, 195.0);
        assert_eq!(mill.for_sale_of(BRAN), 40.0);
        assert_eq!(mill.for_sale_of(FLOUR), 390.0);
        // What the bran brings in counts in the sales the bank lends on
        mill.revenue_ema = 0.0;
        mill.count_costs(0.0);
        assert!((mill.revenue_ema - 6.0 / COST_DAYS).abs() < 1e-9);
    }

    #[test]
    fn the_bakers_sourdough_is_no_by_product() {
        let recipe = Recipe {
            inputs: vec![(FLOUR, 1.0), (YEAST, 0.015)],
            outputs: vec![(BREAD, 3.0), (YEAST, 0.02)],
            ..Default::default()
        };
        assert_eq!(recipe.byproduct(), None);
    }

    #[test]
    fn the_price_of_bran_follows_its_buyers_a_month_at_a_time() {
        let mut mill = mill_company(); // bran at 0.1
        let mut buyer = BankAccount { balance: 1_000.0 };

        // Nobody buys the bran it makes: it piles up, and its price falls by 3 % a month
        mill.inventory.add(BRAN, 3_000.0);
        mill.adjust_byproduct_price(29);
        assert_eq!(mill.byproduct_market.price, 0.1);
        mill.adjust_byproduct_price(30);
        assert!((mill.byproduct_market.price - 0.1 * BYPRODUCT_PRICE_DOWN).abs() < 1e-12);

        // A buyer takes all it makes, and more: its price rises by 3 %
        mill.inventory.add(BRAN, 3_000.0);
        mill.sell_byproduct(4_000.0, &mut buyer);
        mill.adjust_byproduct_price(60);
        let price = 0.1 * BYPRODUCT_PRICE_DOWN * BYPRODUCT_PRICE_UP;
        assert!((mill.byproduct_market.price - price).abs() < 1e-12);
    }

    #[test]
    fn a_company_counts_its_batches_in_progress_in_its_plan() {
        // For 3 kg of pork a day, a week of stock and 299 days of pigs in progress
        let mut farm = pig_company();
        farm.last_demand = 3.0;
        let wanted = 3.0 * (STOCK_DAYS + 299.0);

        // Nothing in progress: it makes the demand, and catches up over the 300 days of a pig
        farm.adjust_market(0, 0.0, 0.1, false);
        assert!((farm.planned_output - (3.0 + wanted / 300.0)).abs() < 1e-9);

        // 12 pigs in progress and 18 kg in stock make it up: it makes just the demand
        farm.batches_in_progress = vec![100; 12];
        farm.adjust_market(1, 18.0, 0.1, false);
        assert!((farm.planned_output - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_company_keeps_the_wage_until_its_goods_are_made() {
        let farm = pig_company(); // a pig takes 300 days; the wage is 1.0
        assert_eq!(farm.cash_reserve(), 300.0);
        let bakery = bread_company(); // a bread takes a day: 60 days of a wage
        assert_eq!(bakery.cash_reserve(), 60.0);
    }

    #[test]
    fn spare_money_is_what_is_left_above_the_reserve() {
        let mut company = bread_company(); // 500 in the bank, sells 5 breads a day
        company.unit_cost = 1.0;

        // Reserve: 60 days × 5 breads × cost 1.0 = 300
        assert_eq!(company.spare_money(), 200.0);
    }
}
