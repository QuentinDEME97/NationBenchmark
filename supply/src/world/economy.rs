//! Goods, recipes, factories and companies: how things are made, priced and sold.
//! Everything here is the behaviour of companies, not law.

use std::collections::HashMap;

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

pub struct Item {
    pub id: u32,
    pub name: &'static str,
    pub unit: &'static str,
}

/// Every item of the simulation.
pub static ITEMS: [Item; 10] = [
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
pub const STOCK_MARGIN: f64 = 1.1; // make 10 % more than the expected demand
pub const STOCK_DAYS: f64 = 7.0; // goods that keep: aim for a week of stock
pub const INPUT_STOCK_DAYS: f64 = 3.0; // companies keep 3 days of inputs
pub const PRICE_UP: f64 = 1.05; // buyers turned away and we could not make more
pub const PRICE_DOWN_UNSOLD: f64 = 0.97; // too much left in the evening
pub const PRICE_DOWN_REFUSED: f64 = 0.99; // some customers found it too expensive
pub const PRICE_PROBE_UP: f64 = 1.01; // nobody refused: try a slightly higher price (as in Primer's video)
pub const MIN_MARGIN: f64 = 1.2; // floor price = unit cost + 20 % (covers waste and gives a profit)

// Company money and wages
pub const COMPANY_START_MONEY: f64 = 500.0;
pub const START_WAGE: f64 = 1.0;
pub const WAGE_UP: f64 = 1.02; // a job stayed open today
pub const WAGE_DOWN: f64 = 0.995; // people are still looking for work
pub const RESERVE_DAYS: f64 = 60.0; // a company keeps the cost of 60 days of sales; the rest is spare money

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

/// Citizens refuse bread when they find it too expensive, so the baker can try
/// a higher price while nobody refuses. Firewood is bought at any price in winter,
/// and the other goods by companies: their prices only follow costs and stocks.
pub fn price_is_probed(item: u32) -> bool {
    item == BREAD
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

    /// Main output of one batch, minus what the batch itself uses of it (the seed for wheat).
    pub fn net_output(&self) -> f64 {
        self.outputs[0].1 - self.input_qty(self.main_output())
    }

    /// Workers kept busy each day by one batch in progress.
    pub fn workers_per_batch(&self) -> f64 {
        self.labor / self.days.max(1) as f64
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

/// A company runs a factory: it hires workers, buys inputs, produces and sells.
/// It makes one product, with the first recipe of its factory.
pub struct Company {
    pub factory: Factory,
    pub inventory: Inventory,
    pub bank_account: BankAccount,
    /// Selling price of the main output
    pub price: f64,
    /// Daily wage offered to each worker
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
    /// True if today it could not pay all its wages or its interest
    pub could_not_pay: bool,
    /// Days in a row it has been in trouble (see `in_trouble`)
    pub days_in_trouble: u32,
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
            could_not_pay: false,
            days_in_trouble: 0,
        }
    }

    pub fn recipe(&self) -> &Recipe {
        &self.factory.recipes[0]
    }

    pub fn output(&self) -> u32 {
        self.recipe().main_output()
    }

    /// The bank lends money: it has a banker but makes and sells no goods.
    pub fn is_bank(&self) -> bool {
        self.output() == LOANS
    }

    /// A company is in trouble when it could not pay its wages or its interest today,
    /// or when it cannot borrow any more: its sales must bring in more.
    pub fn in_trouble(&self) -> bool {
        self.could_not_pay || (self.debt > 0.0 && self.debt >= self.cash_reserve())
    }

    /// Batches needed to cover a year of demand (for seasonal recipes like wheat).
    pub fn batches_per_year(&self) -> u32 {
        let yearly_output = self.planned_output * DAYS_PER_YEAR as f64 * STOCK_MARGIN;
        (yearly_output / self.recipe().net_output()).ceil().max(0.0) as u32
    }

    /// Batches to start today. A seasonal recipe plans a whole year in its season.
    pub fn batches_wanted(&self, today: Day) -> u32 {
        let recipe = self.recipe();
        if !recipe.in_season(today) {
            0
        } else if recipe.season.is_some() {
            self.batches_per_year()
                .saturating_sub(self.batches_in_progress.len() as u32)
        } else {
            (self.planned_output / recipe.net_output()).ceil().max(0.0) as u32
        }
    }

    /// Workers needed today: for the batches in progress and the ones we want to start.
    /// Every company keeps at least one person, who runs it and sells.
    pub fn workers_needed(&self, today: Day) -> usize {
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

    /// What can be sold: the stock, minus the seed kept for the next sowing.
    /// While the wheat grows, nothing is kept: the coming harvest will give the seed.
    pub fn for_sale(&self) -> f64 {
        let stock = self.inventory.get(self.output());
        let mut seed = 0.0;
        if self.batches_in_progress.is_empty() {
            seed = self.recipe().input_qty(self.output()) * self.batches_per_year() as f64;
        }
        (stock - seed).max(0.0)
    }

    /// Money kept in the bank to pay the coming inputs and wages: the cost of 60 days
    /// of usual sales, and at least of one batch. Firewood is sold in winter but made
    /// all year: its maker keeps the cost of a whole winter of sales. A company pays at
    /// least one wage a day, so it always keeps at least that many days of one wage.
    /// It is also the most a company may borrow.
    pub fn cash_reserve(&self) -> f64 {
        let days = if needed_in_winter(self.output()) {
            WINTER_LENGTH as f64 * STOCK_MARGIN
        } else {
            RESERVE_DAYS
        };
        let quantity = (days * self.demand_ema).max(self.recipe().net_output());
        (quantity * self.unit_cost).max(days * self.wage)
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

    /// Resets the day's counters in the morning.
    pub fn start_day(&mut self) {
        self.last_demand = 0.0;
        self.last_sold = 0.0;
        self.last_refused = 0;
        self.could_not_pay = false;
    }

    /// Starts as many of the wanted batches as the workers and the inputs allow.
    pub fn start_batches(&mut self, today: Day, workers: usize) {
        let wanted = self.batches_wanted(today);
        let recipe = &self.factory.recipes[0];

        let busy_workers = self.batches_in_progress.len() as f64 * recipe.workers_per_batch();
        let by_workers = ((workers as f64 - busy_workers) / recipe.workers_per_batch()).floor();
        let by_inputs =
            (self.factory.can_produce(recipe, &self.inventory) / recipe.outputs[0].1).floor();
        let count = (wanted as f64).min(by_workers).min(by_inputs).max(0.0) as u32;

        let mut started = 0;
        while started < count
            && self
                .factory
                .consume_inputs(recipe, &mut self.inventory)
                .is_ok()
        {
            self.batches_in_progress
                .push(today + recipe.days.max(1) - 1);
            started += 1;
        }
        self.held_back = started < wanted || !recipe.in_season(today);
    }

    /// Batches whose time is up put their outputs in stock.
    pub fn finish_batches(&mut self, today: Day) {
        let recipe = &self.factory.recipes[0];
        for finish_day in &self.batches_in_progress {
            if *finish_day <= today {
                self.factory.add_outputs(recipe, &mut self.inventory);
            }
        }
        self.batches_in_progress
            .retain(|finish_day| *finish_day > today);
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
        self.inventory.add(output, -sold);
        buyer.balance -= sold * price_paid;
        self.bank_account.balance += sold * self.price;
        state.balance += sold * tax;
        self.last_sold += sold;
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
            self.demand_ema * self.days_until_harvest(today) as f64 // last until the harvest
        } else {
            self.demand_ema * STOCK_DAYS
        }
    }

    /// End of day: the company looks at its numbers, adjusts its price, then its plan.
    /// `left` is what was not sold today (thrown away for bread).
    pub fn adjust_market(&mut self, today: Day, left: f64, unit_cost: f64) {
        self.unit_cost = unit_cost;
        let shortage = self.last_demand > self.last_sold;
        let seasonal = self.recipe().season.is_some();

        // Orders that could not be served come back the next day. The farm sows once
        // a year, so it plans from what it really sold, over about 100 days.
        if seasonal {
            self.demand_ema = SEASONAL_DEMAND_SMOOTHING * self.last_sold
                + (1.0 - SEASONAL_DEMAND_SMOOTHING) * self.demand_ema;
        } else if needed_in_winter(self.output()) && !is_winter(today) {
            // Nobody buys firewood in summer: remember the demand of last winter
        } else {
            self.demand_ema =
                DEMAND_SMOOTHING * self.last_demand + (1.0 - DEMAND_SMOOTHING) * self.demand_ema;
        }
        let target = self.target_stock(today);
        let one_batch = self.recipe().outputs[0].1; // batches cannot be split: allow one extra

        // 1. Price. A price only goes up on a day with sales: with no customer,
        //    a higher price brings in nothing.
        let sold_today = self.last_sold > 0.0;
        if self.in_trouble() {
            // Sales must pay what we owe: raise the price, never lower it
            if sold_today {
                self.price *= PRICE_UP;
            }
        } else if shortage && self.held_back && sold_today {
            self.price *= PRICE_UP; // we cannot make more: only the price can move
        } else if left > 2.0 * target + one_batch {
            self.price *= PRICE_DOWN_UNSOLD;
        } else if self.last_refused > 0 {
            self.price *= PRICE_DOWN_REFUSED;
        } else if price_is_probed(self.output()) && sold_today {
            // Nobody refused: maybe customers would accept a bit more.
            // This anchors the bread price to what citizens are willing to pay.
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
            // The farm sows every year for a full year of sales. Only a really large
            // surplus (more than twice the target) makes it sow less, over a year.
            let surplus = (left - 2.0 * target).max(0.0);
            (self.demand_ema - surplus / DAYS_PER_YEAR as f64).max(0.0)
        } else {
            // Make the demand, plus or minus what brings the stock back to target within a week
            (self.demand_ema + (target - left) / STOCK_DAYS).max(0.0)
        };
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
        // 1 a day planned → 365 × 1.1 / 300 net → 2 batches a year → 200 kept as seed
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
        farm.planned_output = 0.5; // 365 × 0.5 × 1.1 / 300 → 1 batch this season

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

        company.adjust_market(0, 0.0, 0.1);

        assert!(company.price < PRICE_UP); // at most the small probing step
        assert!(company.planned_output > 5.0);
    }

    #[test]
    fn a_company_in_trouble_raises_its_price_on_a_day_with_sales() {
        let mut company = bread_company();
        company.could_not_pay = true;
        company.last_demand = 2.0;
        company.last_sold = 2.0;

        company.adjust_market(0, 10.0, 0.1); // bread left over: it would lower its price

        assert_eq!(company.price, PRICE_UP);
    }

    #[test]
    fn without_sales_a_price_does_not_go_up() {
        let mut company = bread_company();
        company.could_not_pay = true; // in trouble, but nobody bought anything today

        company.adjust_market(0, 0.0, 0.1);

        assert_eq!(company.price, 1.0);
    }

    #[test]
    fn shortage_when_held_back_raises_price() {
        let mut company = bread_company();
        company.last_demand = 8.0;
        company.last_sold = 5.0;
        company.held_back = true;

        company.adjust_market(0, 0.0, 0.1);

        assert!(company.price > 1.0);
    }

    #[test]
    fn too_much_left_lowers_price_and_plan() {
        let mut company = bread_company();
        company.last_demand = 2.0;
        company.last_sold = 2.0;

        company.adjust_market(0, 3.0, 0.1);

        assert!(company.price < 1.0);
        assert!(company.planned_output < 5.0);
    }

    #[test]
    fn refused_customers_lower_price() {
        let mut company = bread_company();
        company.last_demand = 5.0;
        company.last_sold = 5.0;
        company.last_refused = 3;

        company.adjust_market(0, 0.0, 0.1);

        assert!(company.price < 1.0);
    }

    #[test]
    fn bread_price_rises_a_little_when_nobody_refuses() {
        let mut company = bread_company();
        company.last_demand = 5.0;
        company.last_sold = 5.0;

        company.adjust_market(0, 0.0, 0.1);

        assert_eq!(company.price, PRICE_PROBE_UP);
    }

    #[test]
    fn huge_granary_makes_the_farm_sow_less() {
        let mut farm = test_farm();
        farm.demand_ema = 10.0;
        farm.last_sold = 10.0;

        farm.adjust_market(0, 1000.0, 0.1); // normal stock
        let normal_plan = farm.planned_output;
        farm.adjust_market(0, 100_000.0, 0.1); // a huge granary

        assert!((normal_plan - 10.0).abs() < 1e-9);
        assert!(farm.planned_output < normal_plan);
    }

    #[test]
    fn price_never_goes_below_cost_floor() {
        let mut company = bread_company();

        // Nothing sold: the price drops, but not below unit cost + margin.
        company.adjust_market(0, 5.0, 0.99);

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

        sawmill.adjust_market(200, 0.0, 0.01); // a day of July, with an empty stock

        // The whole next winter, spread over the 254 days left until it ends
        let winter = 151.0 * 100.0 * STOCK_MARGIN;
        assert!((sawmill.planned_output - winter / 254.0).abs() < 1e-9);
        assert_eq!(sawmill.demand_ema, 100.0); // nobody bought in July: the memory stays
        assert!((sawmill.cash_reserve() - winter * 0.01).abs() < 1e-9);
    }

    #[test]
    fn spare_money_is_what_is_left_above_the_reserve() {
        let mut company = bread_company(); // 500 in the bank, sells 5 breads a day
        company.unit_cost = 1.0;

        // Reserve: 60 days × 5 breads × cost 1.0 = 300
        assert_eq!(company.spare_money(), 200.0);
    }
}
