//! The simulated world: people, companies, and the nation that holds them.
//!
//! Nothing here is a law. The laws come from a YAML file and are applied by
//! `crate::law`; `law_view.rs` is the only place where the world shows itself
//! to the law engine.

mod accounts;
mod economy;
mod enterprise;
mod finance;
mod genome;
mod law_view;
mod nation;
mod people;
mod start;
mod trades;

pub use accounts::STATISTICS;
pub use economy::{BREAD, FIREWOOD, FLOUR, WHEAT, item};
pub use finance::Rates;
pub use genome::{GeneRng, Trait};
pub use nation::{Nation, Report};
pub use start::create_nation;
