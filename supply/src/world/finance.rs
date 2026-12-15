//! Money that is lent: the central bank, the bank, and the debts of the companies
//! and of the State.
//!
//! The central bank creates the money it lends and destroys the money paid back to it,
//! loans and interest alike: it is the only place where money appears or disappears.
//! The bank is a company: it borrows from the central bank the money it lends to the
//! other companies, lends it at a higher rate, and lives on the difference.

use super::nation::Nation;
use crate::calendar::DAYS_PER_YEAR;

/// Yearly interest rates, set at the top of `main.rs`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rates {
    /// What the central bank charges the bank and the State
    pub central_bank: f64,
    /// What the bank charges the other companies
    pub bank: f64,
}

impl Nation {
    /// Index of the bank, if the nation has one.
    pub fn bank(&self) -> Option<usize> {
        self.companies.iter().position(|company| company.is_bank())
    }

    /// What the companies owe the bank.
    pub fn loans(&self) -> f64 {
        self.companies
            .iter()
            .filter(|company| !company.is_bank())
            .map(|company| company.debt)
            .sum()
    }

    /// The central bank lends: this money did not exist before.
    fn create_money(&mut self, amount: f64) {
        self.money_created += amount;
    }

    /// Money paid back to the central bank disappears.
    fn destroy_money(&mut self, amount: f64) {
        self.money_destroyed += amount;
    }

    /// Lends `amount` to a company, or as much as it may borrow: what it owes for its
    /// own needs never goes beyond its cash reserve. A company borrows from the bank,
    /// which borrows the same money from the central bank; the bank borrows from the
    /// central bank. Returns the amount lent.
    pub fn lend(&mut self, company: usize, amount: f64) -> f64 {
        let Some(bank) = self.bank() else {
            return 0.0; // no bank, no loan
        };
        let room = self.companies[company].cash_reserve() - self.own_debt(company);
        let lent = amount.min(room);
        if lent <= 0.0 {
            return 0.0;
        }
        self.create_money(lent);
        if company != bank {
            self.companies[bank].debt += lent; // the bank borrows it from the central bank
        }
        self.companies[company].debt += lent;
        self.companies[company].bank_account.balance += lent;
        lent
    }

    /// What a company owes for its own needs. The bank's debt also pays for the loans
    /// it made to the others: only what it owes beyond them counts.
    fn own_debt(&self, company: usize) -> f64 {
        let debt = self.companies[company].debt;
        if self.companies[company].is_bank() {
            (debt - self.loans()).max(0.0)
        } else {
            debt
        }
    }

    /// The companies in the order they pay their debts: the bank last, so that it
    /// has been paid before it pays the central bank.
    fn debtors_in_order(&self) -> Vec<usize> {
        let bank = self.bank();
        let mut order: Vec<usize> = (0..self.companies.len())
            .filter(|&c| Some(c) != bank)
            .collect();
        order.extend(bank);
        order
    }

    /// Every evening, each company pays one day of interest: to the bank at the bank's
    /// rate, and the bank to the central bank at the central bank's rate. Interest a
    /// company cannot pay is still owed: it is added to its debt, and the company
    /// counts as one that could not pay (its price goes up, as for wages).
    pub fn pay_interest(&mut self) {
        let Some(bank) = self.bank() else {
            return;
        };
        for c in self.debtors_in_order() {
            let rate = if c == bank {
                self.rates.central_bank
            } else {
                self.rates.bank
            };
            let due = self.companies[c].debt * rate / DAYS_PER_YEAR as f64;
            let paid = due.min(self.companies[c].bank_account.balance);
            self.companies[c].bank_account.balance -= paid;
            self.companies[c].debt += due - paid;
            if c == bank {
                self.destroy_money(paid);
            } else {
                self.companies[bank].bank_account.balance += paid;
            }
            if paid < due {
                self.companies[c].could_not_pay = true;
            }
        }
    }

    /// Debts come before dividends: every evening, each company pays back what it can
    /// from its spare money (what it has beyond its cash reserve). The bank passes on
    /// to the central bank at once what a company pays back: that money was the
    /// central bank's. The bank pays back its own loans last, from its own spare money.
    pub fn repay_debts(&mut self) {
        let Some(bank) = self.bank() else {
            return;
        };
        for c in self.debtors_in_order() {
            let paid = self.companies[c].debt.min(self.companies[c].spare_money());
            if paid <= 0.0 {
                continue;
            }
            self.companies[c].debt -= paid;
            self.companies[c].bank_account.balance -= paid;
            if c != bank {
                self.companies[bank].debt -= paid; // passed on to the central bank
            }
            self.destroy_money(paid);
        }
    }

    /// A company in trouble for a whole year goes bankrupt: its debt is wiped out.
    /// The bank loses the loan, and the central bank wipes out what the bank owed it
    /// for that loan: the money lent stays in the nation. The company starts again,
    /// free of debt.
    pub fn check_bankruptcies(&mut self) {
        let Some(bank) = self.bank() else {
            return;
        };
        for c in 0..self.companies.len() {
            if c == bank {
                continue;
            }
            let company = &mut self.companies[c];
            if company.in_trouble() {
                company.days_in_trouble += 1;
            } else {
                company.days_in_trouble = 0;
            }
            if company.days_in_trouble >= DAYS_PER_YEAR as u32 {
                let debt = company.debt;
                company.debt = 0.0;
                company.days_in_trouble = 0;
                let bank = &mut self.companies[bank];
                bank.debt = (bank.debt - debt).max(0.0);
                self.bankruptcies += 1;
                self.debts_written_off += debt;
            }
        }
    }

    /// The State borrows from the central bank, with no limit.
    pub fn state_borrows(&mut self, amount: f64) {
        self.create_money(amount);
        self.state_debt += amount;
        self.treasury.balance += amount;
    }

    /// The State "rolls" its debt: it never pays it back, it borrows again when a loan
    /// ends. It only pays the interest, on the last day of each year, and borrows again
    /// when the treasury cannot pay it.
    pub fn state_interest(&mut self) {
        self.state_interest_due += self.state_debt * self.rates.central_bank / DAYS_PER_YEAR as f64;
        let last_day_of_the_year = (self.day + 1) % DAYS_PER_YEAR == 0;
        if last_day_of_the_year {
            let due = self.state_interest_due;
            if self.treasury.balance < due {
                self.state_borrows(due - self.treasury.balance);
            }
            self.treasury.balance -= due;
            self.destroy_money(due);
            self.state_interest_due = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::economy::{BREAD, COMPANY_START_MONEY, Company, Factory, LOANS, Recipe};

    /// A company making 10 of `item` a day with one worker, wage 1.0.
    fn company(name: &str, item: u32) -> Company {
        let recipe = Recipe {
            outputs: vec![(item, 10.0)],
            labor: 1.0,
            days: 1,
            ..Default::default()
        };
        let factory = Factory {
            name: name.to_string(),
            recipes: vec![recipe],
        };
        Company::new(factory, 1.0, 10.0)
    }

    /// A bakery (company 0) and the bank (company 1). The central bank lends at 5 %
    /// a year, the bank at 10 %. The bakery's reserve is 60 days of a wage of 1.0.
    fn nation_with_bank() -> Nation {
        let mut nation = Nation::new(1, "Test");
        nation.companies.push(company("bakery", BREAD));
        nation.companies.push(company("bank", LOANS));
        nation.rates = Rates {
            central_bank: 0.05,
            bank: 0.10,
        };
        nation
    }

    #[test]
    fn a_loan_is_new_money_lent_through_the_bank() {
        let mut nation = nation_with_bank();

        assert_eq!(nation.lend(0, 25.0), 25.0);

        assert_eq!(nation.companies[0].debt, 25.0); // the bakery owes the bank
        assert_eq!(nation.companies[1].debt, 25.0); // the bank owes the central bank
        assert_eq!(
            nation.companies[0].bank_account.balance,
            COMPANY_START_MONEY + 25.0
        );
        assert_eq!(nation.money_created, 25.0);
    }

    #[test]
    fn a_company_borrows_no_more_than_its_reserve() {
        let mut nation = nation_with_bank();

        assert_eq!(nation.lend(0, 100.0), 60.0);
        assert_eq!(nation.lend(0, 1.0), 0.0);
        assert!(nation.companies[0].in_trouble()); // it can borrow no more
    }

    #[test]
    fn interest_goes_to_the_bank_then_to_the_central_bank() {
        let mut nation = nation_with_bank();
        nation.lend(0, 36.5);

        nation.pay_interest();

        // One day at 10 % a year on 36.5 is 0.01; the bank pays 0.005 at 5 %
        let bakery = nation.companies[0].bank_account.balance;
        let bank = nation.companies[1].bank_account.balance;
        assert!((bakery - (COMPANY_START_MONEY + 36.5 - 0.01)).abs() < 1e-9);
        assert!((bank - (COMPANY_START_MONEY + 0.01 - 0.005)).abs() < 1e-9);
        assert!((nation.money_destroyed - 0.005).abs() < 1e-9);
    }

    #[test]
    fn interest_that_cannot_be_paid_is_added_to_the_debt() {
        let mut nation = nation_with_bank();
        nation.lend(0, 36.5);
        nation.companies[0].bank_account.balance = 0.0;

        nation.pay_interest();

        assert!((nation.companies[0].debt - 36.51).abs() < 1e-9);
        assert!(nation.companies[0].could_not_pay);
    }

    #[test]
    fn debts_are_paid_back_from_spare_money_and_the_money_disappears() {
        let mut nation = nation_with_bank();
        nation.lend(0, 50.0); // it has 550, and keeps 60 in reserve

        nation.repay_debts();

        assert_eq!(nation.companies[0].debt, 0.0);
        assert_eq!(nation.companies[1].debt, 0.0);
        assert_eq!(
            nation.companies[0].bank_account.balance,
            COMPANY_START_MONEY
        );
        assert_eq!(nation.money_destroyed, 50.0);
    }

    #[test]
    fn a_company_in_trouble_for_a_year_goes_bankrupt() {
        let mut nation = nation_with_bank();
        nation.lend(0, 60.0); // all it may borrow
        nation.companies[0].bank_account.balance = 0.0; // and nothing left

        for _ in 0..DAYS_PER_YEAR {
            nation.check_bankruptcies();
        }

        assert_eq!(nation.bankruptcies, 1);
        assert_eq!(nation.companies[0].debt, 0.0);
        assert_eq!(nation.companies[1].debt, 0.0); // wiped out by the central bank
        assert_eq!(nation.debts_written_off, 60.0);
    }

    #[test]
    fn the_state_rolls_its_debt_and_pays_interest_once_a_year() {
        let mut nation = nation_with_bank();
        nation.state_borrows(365.0);
        nation.treasury.balance = 0.0; // all spent

        for day in 0..DAYS_PER_YEAR {
            nation.day = day;
            nation.state_interest();
        }

        // 5 % of 365 is 18.25, borrowed again on the last day to pay it
        assert!((nation.state_debt - 383.25).abs() < 1e-9);
        assert!(nation.treasury.balance.abs() < 1e-9);
        assert!((nation.money_destroyed - 18.25).abs() < 1e-9);
    }
}
