//! Money that is lent: the central bank, the bank, and the debts of the companies
//! and of the State.
//!
//! The central bank creates the money it lends and destroys the money paid back to it,
//! loans and interest alike: it is the only place where money appears or disappears.
//! The bank is a company: it borrows from the central bank the money it lends to the
//! other companies, lends it at a higher rate, and lives on the difference.

use super::nation::Nation;
use crate::calendar::{DAYS_PER_YEAR, Day};

/// A loan for wages or inputs is paid back over a year.
pub const LOAN_DAYS: Day = 365;
/// A loan that founds a company is paid back over five years.
pub const FOUNDING_LOAN_DAYS: Day = 5 * 365;
/// An instalment not paid pushes the end of a loan back by a day (half of one by half a
/// day), up to ten years after the loan was taken. Beyond, the company defaults.
pub const MAX_LOAN_DAYS: Day = 10 * 365;
/// The bank lends while a company's instalments stay under 35 % of its sales.
pub const MAX_INSTALMENTS_SHARE: f64 = 0.35;

/// A loan from the bank to a company, paid back a little every day until its end.
#[derive(Clone, Debug)]
pub struct Loan {
    /// What is left to pay back
    pub left: f64,
    /// The day it was taken
    pub start_day: Day,
    /// The first day an instalment is due: later for a new farm, after its first harvest
    pub first_due: Day,
    /// The last day an instalment is due. What is not paid of an instalment pushes it
    /// back: a whole instalment by a day, half of one by half a day.
    pub end_day: f64,
}

impl Loan {
    /// Today's instalment: what is left, shared over the days left until the end.
    pub fn instalment(&self, today: Day) -> f64 {
        if today < self.first_due {
            return 0.0;
        }
        self.left / (self.end_day - today as f64 + 1.0).max(1.0)
    }
}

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

    /// Lends `amount` to a company, or as much as the bank allows, to be paid back over a
    /// year: its instalments must stay under 35 % of its sales. A company borrows from
    /// the bank, which borrows the same money from the central bank. The bank itself
    /// borrows from the central bank for its own needs, up to its cash reserve. Returns
    /// the amount lent.
    pub fn lend(&mut self, company: usize, amount: f64) -> f64 {
        let Some(bank) = self.bank() else {
            return 0.0; // no bank, no loan
        };
        let today = self.day;
        let room = if company == bank {
            self.companies[bank].cash_reserve() - self.bank_own_debt()
        } else {
            let lender = &self.companies[company];
            let instalments = lender.instalments(today + 1);
            (MAX_INSTALMENTS_SHARE * lender.revenue_ema - instalments) * LOAN_DAYS as f64
        };
        let lent = amount.min(room);
        if lent <= 0.0 {
            return 0.0;
        }
        self.create_money(lent);
        if company == bank {
            self.companies[bank].debt += lent;
        } else {
            self.give_loan(company, lent, today + 1, LOAN_DAYS);
        }
        self.companies[company].bank_account.balance += lent;
        lent
    }

    /// What the bank owes for its own needs: its debt also pays for the loans it made to
    /// the others, and only what it owes beyond them counts.
    fn bank_own_debt(&self) -> f64 {
        match self.bank() {
            Some(bank) => (self.companies[bank].debt - self.loans()).max(0.0),
            None => 0.0,
        }
    }

    /// Lends a new private company what its founder lacks, whatever its sales: it has
    /// none yet. Paid back over five years from `first_due` (after its first harvest
    /// for a farm). A company taken over borrows the same way what its buyer lacks.
    /// See enterprise.rs. Returns the amount lent: nothing without a bank.
    pub fn lend_to_found(&mut self, company: usize, amount: f64, first_due: Day) -> f64 {
        if self.bank().is_none() || amount <= 0.0 {
            return 0.0; // no bank, no loan
        }
        self.create_money(amount);
        self.give_loan(company, amount, first_due, FOUNDING_LOAN_DAYS);
        self.companies[company].bank_account.balance += amount;
        amount
    }

    /// Records a loan of the bank to a company, paid back in `days` instalments from
    /// `first_due`; the bank borrows the same money from the central bank.
    fn give_loan(&mut self, company: usize, amount: f64, first_due: Day, days: Day) {
        if let Some(bank) = self.bank() {
            self.companies[bank].debt += amount;
        }
        let start_day = self.day;
        let borrower = &mut self.companies[company];
        borrower.debt += amount;
        borrower.loans.push(Loan {
            left: amount,
            start_day,
            first_due,
            end_day: (first_due + days - 1) as f64,
        });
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
    /// company cannot pay is still owed: it is added to its debt.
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
            let company = &mut self.companies[c];
            company.bank_account.balance -= paid;
            company.debt += due - paid;
            if let Some(loan) = company.loans.first_mut() {
                loan.left += due - paid; // what it could not pay is borrowed
            }
            if c == bank {
                self.destroy_money(paid);
            } else {
                self.companies[bank].bank_account.balance += paid;
            }
        }
    }

    /// Debts come before dividends. Every evening, each company pays the day's instalment
    /// of each loan from its money; what it cannot pay of an instalment pushes the end of
    /// that loan back (see `Loan`). Then it pays back what it can from its spare money (what
    /// it has beyond its cash reserve), loans not yet due aside. The bank passes on to the
    /// central bank at once what a company pays back: that money was the central bank's.
    /// The bank pays back its own loans last, from its own spare money.
    pub fn repay_debts(&mut self) {
        let Some(bank) = self.bank() else {
            return;
        };
        let today = self.day;
        for c in self.debtors_in_order() {
            if c == bank {
                let paid = self.companies[bank]
                    .debt
                    .min(self.companies[bank].spare_money());
                if paid > 0.0 {
                    self.companies[bank].debt -= paid;
                    self.companies[bank].bank_account.balance -= paid;
                    self.destroy_money(paid);
                }
                continue;
            }
            let mut paid_back = 0.0;
            let company = &mut self.companies[c];
            for loan in &mut company.loans {
                let due = loan.instalment(today);
                let paid = due.min(company.bank_account.balance);
                loan.left -= paid;
                company.bank_account.balance -= paid;
                paid_back += paid;
                if paid < due - 1e-9 {
                    loan.end_day += (due - paid) / due;
                    if loan.end_day > (loan.start_day + MAX_LOAN_DAYS) as f64 {
                        company.defaulted = true;
                    }
                }
            }
            // Spare money pays back the loans already due, the oldest first
            let mut spare = company.spare_money();
            for loan in company
                .loans
                .iter_mut()
                .filter(|loan| today >= loan.first_due)
            {
                let paid = loan.left.min(spare);
                loan.left -= paid;
                company.bank_account.balance -= paid;
                spare -= paid;
                paid_back += paid;
            }
            company.loans.retain(|loan| loan.left > 1e-9);
            company.debt = company.loans.iter().map(|loan| loan.left).sum();
            self.companies[bank].debt -= paid_back; // passed on to the central bank
            self.destroy_money(paid_back);
        }
    }

    /// A company that cannot pay back a loan even ten years after taking it defaults. A
    /// public company goes bankrupt: its debt is wiped out, and it starts again, free of
    /// debt. A private company closes for good (see `close_company`). Either way the bank
    /// loses the loans, and the central bank wipes out what the bank owed it for them:
    /// the money lent stays in the nation.
    pub fn check_bankruptcies(&mut self) {
        for c in 0..self.companies.len() {
            if !self.companies[c].defaulted || self.companies[c].closed {
                continue;
            }
            self.accounts.failures += 1.0;
            if self.companies[c].is_private() {
                self.close_company(c);
            } else {
                let company = &mut self.companies[c];
                let debt = company.debt;
                company.debt = 0.0;
                company.loans.clear();
                company.defaulted = false;
                self.bankruptcies += 1;
                self.write_off(0.0, debt);
            }
        }
    }

    /// What the bank gets back from a company that fails, and what it loses. It passes
    /// on to the central bank what it gets back, which destroys that money, and the
    /// central bank wipes out what the bank owed it for the rest.
    pub(super) fn write_off(&mut self, repaid: f64, wiped: f64) {
        if let Some(bank) = self.bank() {
            let bank = &mut self.companies[bank];
            bank.debt = (bank.debt - repaid - wiped).max(0.0);
        }
        self.destroy_money(repaid);
        self.debts_written_off += wiped;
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
            self.accounts.state_interest += due;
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
    fn the_bank_lends_while_instalments_stay_under_35_percent_of_sales() {
        let mut nation = nation_with_bank(); // the bakery sells 10 a day

        // Instalments of 3.5 a day at most: 3.5 × 365 days
        assert!((nation.lend(0, 2_000.0) - 1_277.5).abs() < 1e-9);
        assert_eq!(nation.lend(0, 1.0), 0.0);
    }

    #[test]
    fn an_instalment_not_paid_pushes_back_the_end_of_the_loan() {
        let mut nation = nation_with_bank();
        nation.lend(0, 36.5); // over a year: 0.1 a day, from tomorrow
        assert_eq!(nation.companies[0].loans[0].end_day, LOAN_DAYS as f64);

        nation.companies[0].bank_account.balance = 0.0;
        nation.day = 1;
        nation.repay_debts();
        assert_eq!(nation.companies[0].loans[0].end_day, LOAN_DAYS as f64 + 1.0);

        nation.companies[0].bank_account.balance = 0.05; // half of the next one
        nation.day = 2;
        nation.repay_debts();
        assert!((nation.companies[0].loans[0].end_day - (LOAN_DAYS as f64 + 1.5)).abs() < 1e-9);
        assert!(!nation.companies[0].defaulted);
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
        assert!((nation.companies[0].loans[0].left - 36.51).abs() < 1e-9);
    }

    #[test]
    fn debts_are_paid_back_from_spare_money_and_the_money_disappears() {
        let mut nation = nation_with_bank();
        nation.lend(0, 50.0); // it has 550, and keeps 60 in reserve

        nation.day = 1; // the loan is due from the next day
        nation.repay_debts();

        assert_eq!(nation.companies[0].debt, 0.0);
        assert!(nation.companies[0].loans.is_empty());
        assert!(nation.companies[1].debt.abs() < 1e-9);
        let balance = nation.companies[0].bank_account.balance;
        assert!((balance - COMPANY_START_MONEY).abs() < 1e-9);
        assert!((nation.money_destroyed - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_company_that_cannot_pay_back_in_ten_years_goes_bankrupt() {
        let mut nation = nation_with_bank();
        nation.lend(0, 60.0);
        nation.companies[0].bank_account.balance = 0.0; // and nothing left
        let loan = &mut nation.companies[0].loans[0];
        loan.end_day = (loan.start_day + MAX_LOAN_DAYS) as f64; // pushed back as far as it goes

        nation.day = 1;
        nation.repay_debts(); // one more instalment it cannot pay
        nation.check_bankruptcies();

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
