//! The law engine.
//!
//! Laws are written in a YAML file (see `laws/default.yaml`). The engine reads them,
//! checks them against the legal vocabulary (`schema.rs`), then applies them every
//! day to any world that implements the `World` trait.
//!
//! The engine knows nothing about citizens, companies or bread: it only sees
//! entities, their fields and their relations, as the world shows them.

mod expr;
mod legislation;
mod reading;
mod schema;

pub use legislation::{Legislation, entity_value};
pub use schema::{Action, EntityKind, ITEMS, NATION_FIELDS, Relation};

use crate::calendar::Day;

/// A handle to one entity of the world. Laws never hold the world's data,
/// only these handles: the world turns them back into citizens or companies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntityRef {
    /// A citizen, by id
    Citizen(u32),
    /// A company, by its position in the list of companies
    Company(usize),
    /// The State and its treasury
    State,
}

impl EntityRef {
    pub fn kind(&self) -> EntityKind {
        match self {
            EntityRef::Citizen(_) => EntityKind::Citizen,
            EntityRef::Company(_) => EntityKind::Company,
            EntityRef::State => EntityKind::State,
        }
    }
}

/// What the law engine needs from the world. The world implements it
/// (`world/law_view.rs`); the engine never depends on the world itself.
pub trait World {
    /// Today's day number.
    fn day(&self) -> Day;

    /// Every entity of a kind: `entity: Company` → all the companies.
    fn all(&self, kind: EntityKind) -> Vec<EntityRef>;

    /// The entities linked to `from`: `to: employees`, `who: employees`, `target.children`...
    fn related(&self, from: EntityRef, relation: Relation) -> Vec<EntityRef>;

    /// A number about one entity: `self.wage`, `target.age`.
    /// The names are checked when the laws are loaded.
    fn field(&self, of: EntityRef, name: &str) -> f64;

    /// The current price of an item: `price.bread`.
    fn price(&self, item: &str) -> f64;

    /// A number about the whole nation: `nation.population`.
    fn nation(&self, name: &str) -> f64;

    /// The item a company makes, by name, for `makes:` in a rule.
    /// None for citizens and the State.
    fn makes(&self, of: EntityRef) -> Option<String>;

    /// The money an entity has.
    fn balance(&self, of: EntityRef) -> f64;

    /// Moves money from one entity to another, never more than `from` has.
    /// Returns the amount moved.
    fn transfer(&mut self, from: EntityRef, to: EntityRef, amount: f64) -> f64;

    /// Lends `amount` to a payer who lacks money to pay what a law requires.
    /// Returns the amount lent: 0 for those who cannot borrow.
    fn borrow(&mut self, who: EntityRef, amount: f64) -> f64;
}
