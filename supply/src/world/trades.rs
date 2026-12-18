//! Trades that the world knows but that nobody practises on day 0. When customers want
//! what one of them makes and nobody sells it, an entrepreneur may found it (see
//! enterprise.rs): the citizens who wish for charcuterie bring a charcutier, whose need
//! for pork brings a pig farmer. Labour and yields are orders of magnitude, to refine.

use super::economy::{BRAN, CHARCUTERIE, Factory, PORK, Recipe, SALT, WATER};

/// A pig farm fattens its pigs on the mills' bran, in about 300 days. A pig eats 4.4 to
/// 5.4 kg of feed for a kilo of weight gained (Sanders Spencer, The Pig), more on bran
/// alone: 500 kg of bran, and 5 L of water a day, make a pig of about 75 kg of meat. A
/// swineherd looks after 30 pigs: 10 worker-days a pig.
pub fn pig_farm() -> Factory {
    Factory {
        name: "pig farm".to_string(),
        recipes: vec![Recipe {
            inputs: vec![(BRAN, 500.0), (WATER, 1500.0)],
            outputs: vec![(PORK, 75.0)],
            labor: 10.0,
            days: 300,
            season: None,
        }],
    }
}

/// A charcuterie salts and dries a pig a day, piece by piece: a tenth of a pig, 7.5 kg of
/// pork, and 450 g of salt (about 6 kg for 100 kg of ham) give 5.25 kg of hams and
/// sausages after 90 days of salting and drying, which take off about 30 % of the weight
/// (a guess).
pub fn charcuterie() -> Factory {
    Factory {
        name: "charcuterie".to_string(),
        recipes: vec![Recipe {
            inputs: vec![(PORK, 7.5), (SALT, 0.45)],
            outputs: vec![(CHARCUTERIE, 5.25)],
            labor: 0.1,
            days: 90,
            season: None,
        }],
    }
}

/// The trades nobody practises at first.
pub fn new_trades() -> Vec<Factory> {
    vec![pig_farm(), charcuterie()]
}

/// The trade nobody practises at first that makes this item, if there is one.
pub fn new_trade_making(item: u32) -> Option<Factory> {
    new_trades()
        .into_iter()
        .find(|factory| factory.recipes[0].main_output() == item)
}
