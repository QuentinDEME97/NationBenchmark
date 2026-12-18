//! Money that is lent: the central bank, the bank, and the debts of the companies
//! and of the State.
//!
//! The central bank creates the money it lends and destroys the money paid back to it,
//! loans and interest alike: it is the only place where money appears or disappears.
//! The bank is a company: it borrows from the central bank the money it lends to the
//! other companies, and lends it at a higher rate. It bears its losses: what a company
//! that fails does not pay back, the bank still owes the central bank. Its rates follow
//! what lending costs it, as a company's price follows its costs (see `set_bank_rates`).

use super::economy::MIN_MARGIN;
use super::nation::Nation;
use crate::calendar::{DAYS_PER_YEAR, Day};

/// A loan for wages or inputs is paid back over a year.
pub const LOAN_DAYS: Day = 365;
/// A loan that founds a company is paid back over five years.
pub const FOUNDING_LOAN_DAYS: Day = 5 * 365;
/// An instalment not paid pushes the end of a loan back by a day (half of one by half a
/// day), up to ten years after the loan was taken. Beyond, the company defaults.
pub const MAX_LOAN_DAYS: Day = 10 * 365;
/// The bank lends while a company's instalments and interest stay under 35 % of its sales.
pub const MAX_INSTALMENTS_SHARE: f64 = 0.35;
/// The bank sets its rates on what lending cost it over about a year.
pub const BANK_COST_DAYS: f64 = 365.0;

/// A loan from the bank to a company, paid back a little every day until its end.
#[derive(Clone, Debug)]
pub struct Loan {
    /// What is left to pay back: what was lent, and the interest the company could not pay
    pub left: f64,
    /// Of what is left, what the bank lent and still owes the central bank for it. A
    /// payment goes to the interest owed first.
    pub lent: f64,
    /// A loan that founded a company, or bought one: such loans fail more often, and
    /// pay a higher rate for it
    pub founding: bool,
    /// Its yearly rate: the bank's rate for its kind on the day it was taken, for good
    pub rate: f64,
    /// The day it was taken
    pub start_day: Day,
    /// The first day an instalment is due: later for a new farm, after its first harvest
    pub first_due: Day,
    /// The last day an instalment is due. What is not paid of an instalment pushes it
    /// back: a whole instalment by a day, half of one by half a day.
    pub end_day: f64,
}

impl Loan {
    /// A loan of `amount` at a yearly `rate`, taken on `start_day`, paid back from
    /// `first_due` until `end_day`.
    pub fn new(
        amount: f64,
        founding: bool,
        rate: f64,
        start_day: Day,
        first_due: Day,
        end_day: f64,
    ) -> Loan {
        Loan {
            left: amount,
            lent: amount,
            founding,
            rate,
            start_day,
            first_due,
            end_day,
        }
    }

    /// Today's instalment: what is left, shared over the days left until the end.
    pub fn instalment(&self, today: Day) -> f64 {
        if today < self.first_due {
            return 0.0;
        }
        self.left / (self.end_day - today as f64 + 1.0).max(1.0)
    }

    /// Takes a payment off the loan: the interest owed first, then what was lent.
    /// Returns the part that pays back what was lent.
    pub fn pay(&mut self, amount: f64) -> f64 {
        self.left -= amount;
        let lent_back = (self.lent - self.left).max(0.0);
        self.lent -= lent_back;
        lent_back
    }
}

/// Yearly interest rates. The central bank's is set at the top of `main.rs`; the bank's
/// start at the rate set there, then follow what lending costs it (see `set_bank_rates`).
/// A loan keeps the rate of the day it was taken.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rates {
    /// What the central bank charges the bank and the State
    pub central_bank: f64,
    /// What the bank charges today for a loan for wages or inputs
    pub bank: f64,
    /// What it charges today for a loan that founds or buys a company
    pub founding: f64,
}

/// What lending costs the bank, each day on average over about a year
/// (`BANK_COST_DAYS`), and what it lends: its rates follow them.
#[derive(Clone, Debug, Default)]
pub struct BankCosts {
    /// The interest it owes the central bank
    pub interest: f64,
    /// The wages it pays
    pub wages: f64,
    /// What it lent and lost: on loans for wages or inputs, and on founding loans
    pub losses: f64,
    pub founding_losses: f64,
    /// What it lends, and of that, on founding loans
    pub lent: f64,
    pub founding_lent: f64,
    /// What it lost today, not yet in the averages
    lost_today: f64,
    founding_lost_today: f64,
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

    /// What the bank lent the companies and did not get back yet, the interest they
    /// could not pay aside: in all, and on founding loans.
    pub fn lent(&self) -> (f64, f64) {
        let loans = self.companies.iter().flat_map(|company| &company.loans);
        loans.fold((0.0, 0.0), |(all, founding), loan| {
            let on_founding = if loan.founding { loan.lent } else { 0.0 };
            (all + loan.lent, founding + on_founding)
        })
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
    /// year: its instalments and interest must stay under 35 % of its sales. A company
    /// borrows from
    /// the bank, which borrows the same money from the central bank. The bank itself
    /// borrows from the central bank for its own needs, as long as what it owes for them
    /// and for its losses stays under its cash reserve. Returns the amount lent.
    pub fn lend(&mut self, company: usize, amount: f64) -> f64 {
        let Some(bank) = self.bank() else {
            return 0.0; // no bank, no loan
        };
        let today = self.day;
        let lent = amount.min(self.credit_room(company));
        if lent <= 0.0 {
            return 0.0;
        }
        self.create_money(lent);
        if company == bank {
            self.companies[bank].debt += lent;
        } else {
            self.give_loan(company, lent, today + 1, LOAN_DAYS, false);
        }
        self.companies[company].bank_account.balance += lent;
        lent
    }

    /// What the bank would still lend a company today (see `lend`): as long as what it
    /// pays each day on its loans, instalments and interest, stays under 35 % of its
    /// sales, the new loan's included at today's rate. Nothing without a bank.
    pub fn credit_room(&self, company: usize) -> f64 {
        let Some(bank) = self.bank() else {
            return 0.0;
        };
        let room = if company == bank {
            self.companies[bank].cash_reserve() - self.bank_own_debt()
        } else {
            let lender = &self.companies[company];
            let paid = lender.instalments(self.day + 1) + lender.interest_per_day();
            // Each unit lent costs a day's instalment and a day's interest
            let per_unit = 1.0 / LOAN_DAYS as f64 + self.rates.bank / DAYS_PER_YEAR as f64;
            (MAX_INSTALMENTS_SHARE * lender.revenue_ema - paid) / per_unit
        };
        room.max(0.0)
    }

    /// What the bank owes for its own needs and for its losses: its debt also pays for
    /// what it lent the others, and only what it owes beyond that counts.
    pub fn bank_own_debt(&self) -> f64 {
        match self.bank() {
            Some(bank) => (self.companies[bank].debt - self.lent().0).max(0.0),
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
        self.give_loan(company, amount, first_due, FOUNDING_LOAN_DAYS, true);
        self.companies[company].bank_account.balance += amount;
        amount
    }

    /// Records a loan of the bank to a company, paid back in `days` instalments from
    /// `first_due`; the bank borrows the same money from the central bank.
    fn give_loan(
        &mut self,
        company: usize,
        amount: f64,
        first_due: Day,
        days: Day,
        founding: bool,
    ) {
        if let Some(bank) = self.bank() {
            self.companies[bank].debt += amount;
        }
        let end_day = (first_due + days - 1) as f64;
        let rate = if founding {
            self.rates.founding
        } else {
            self.rates.bank
        };
        let loan = Loan::new(amount, founding, rate, self.day, first_due, end_day);
        let borrower = &mut self.companies[company];
        borrower.debt += amount;
        borrower.loans.push(loan);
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

    /// Every evening, each company pays a day of interest on each of its loans, at the
    /// rate of the loan, and the bank pays the central bank at the central bank's rate.
    /// Interest a company cannot pay is still owed: it is added to the loan.
    pub fn pay_interest(&mut self) {
        let Some(bank) = self.bank() else {
            return;
        };
        let rates = self.rates;
        let year = DAYS_PER_YEAR as f64;
        for c in self.debtors_in_order() {
            let company = &mut self.companies[c];
            if c == bank {
                let due = company.debt * rates.central_bank / year;
                let paid = due.min(company.bank_account.balance);
                company.bank_account.balance -= paid;
                company.debt += due - paid;
                self.destroy_money(paid);
                continue;
            }
            let mut received = 0.0;
            for loan in &mut company.loans {
                let due = loan.left * loan.rate / year;
                let paid = due.min(company.bank_account.balance);
                company.bank_account.balance -= paid;
                loan.left += due - paid; // what it could not pay is borrowed
                received += paid;
            }
            company.debt = company.loans.iter().map(|loan| loan.left).sum();
            self.companies[bank].bank_account.balance += received;
        }
    }

    /// Debts come before dividends. Every evening, each company pays the day's instalment
    /// of each loan from its money; what it cannot pay of an instalment pushes the end of
    /// that loan back (see `Loan`). Then it pays back what it can from its spare money (what
    /// it has beyond its cash reserve), loans not yet due aside. A payment goes to the
    /// interest owed first, which the bank keeps; the rest pays back what was lent, and
    /// the bank passes it on to the central bank at once: that money was the central
    /// bank's. The bank pays back last what it owes for its own needs and its losses, from
    /// its own spare money.
    pub fn repay_debts(&mut self) {
        let Some(bank) = self.bank() else {
            return;
        };
        let today = self.day;
        for c in self.debtors_in_order() {
            if c == bank {
                let paid = self.bank_own_debt().min(self.companies[bank].spare_money());
                if paid > 0.0 {
                    self.companies[bank].debt -= paid;
                    self.companies[bank].bank_account.balance -= paid;
                    self.destroy_money(paid);
                }
                continue;
            }
            let (mut lent_back, mut interest) = (0.0, 0.0);
            let company = &mut self.companies[c];
            for loan in &mut company.loans {
                let due = loan.instalment(today);
                let paid = due.min(company.bank_account.balance);
                company.bank_account.balance -= paid;
                let back = loan.pay(paid);
                lent_back += back;
                interest += paid - back;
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
                company.bank_account.balance -= paid;
                spare -= paid;
                let back = loan.pay(paid);
                lent_back += back;
                interest += paid - back;
            }
            company.loans.retain(|loan| loan.left > 1e-9);
            company.debt = company.loans.iter().map(|loan| loan.left).sum();
            self.companies[bank].bank_account.balance += interest;
            self.companies[bank].debt -= lent_back;
            self.destroy_money(lent_back);
        }
    }

    /// A company that cannot pay back a loan even ten years after taking it defaults. A
    /// public company goes bankrupt: its debt is wiped out, and it starts again, free of
    /// debt. A private company closes for good (see `close_company`). Either way the bank
    /// loses the loans (see `write_off`).
    pub fn check_bankruptcies(&mut self) {
        for c in 0..self.companies.len() {
            if !self.companies[c].defaulted || self.companies[c].closed {
                continue;
            }
            self.accounts.failures += 1.0;
            if self.companies[c].is_private() {
                self.close_company(c);
            } else {
                self.write_off(c, 0.0);
                self.bankruptcies += 1;
            }
        }
    }

    /// A company fails on its loans: `repaid` of its money pays back what it can, the
    /// interest owed first, and the rest of its debt is wiped out. The bank keeps the
    /// interest and passes on to the central bank what pays back what it lent. What it
    /// lent and lost, it still owes the central bank: its rates will make its next
    /// borrowers pay for it (see `set_bank_rates`).
    pub(super) fn write_off(&mut self, c: usize, repaid: f64) {
        let company = &mut self.companies[c];
        let mut money = repaid;
        let (mut lent_back, mut interest) = (0.0, 0.0);
        let (mut lost, mut founding_lost) = (0.0, 0.0);
        for loan in &mut company.loans {
            let paid = loan.left.min(money);
            money -= paid;
            let back = loan.pay(paid);
            lent_back += back;
            interest += paid - back;
            if loan.founding {
                founding_lost += loan.lent;
            } else {
                lost += loan.lent;
            }
        }
        let paid = repaid - money;
        company.bank_account.balance -= paid;
        self.debts_written_off += company.debt - paid;
        company.debt = 0.0;
        company.loans.clear();
        company.defaulted = false;
        if let Some(bank) = self.bank() {
            self.companies[bank].bank_account.balance += interest;
            self.companies[bank].debt -= lent_back;
        }
        self.destroy_money(lent_back);
        self.bank_costs.lost_today += lost;
        self.bank_costs.founding_lost_today += founding_lost;
    }

    /// Every evening the bank sets its rates for tomorrow, as a company sets its price:
    /// what lending cost it over about a year (the interest it owes the central bank, the
    /// wages it pays, what it lent and lost) over what it lends, and a fifth more
    /// (`MIN_MARGIN`). A loan for wages or inputs pays that rate; a founding loan also
    /// pays for the founding loans lost, over what the bank lends on them. The first
    /// year, before it knows its costs, it keeps the rates it started with.
    pub fn set_bank_rates(&mut self) {
        let Some(bank) = self.bank() else {
            return;
        };
        let year = DAYS_PER_YEAR as f64;
        let interest = self.companies[bank].debt * self.rates.central_bank / year;
        let wages: f64 = self
            .citizens
            .iter()
            .filter(|citizen| citizen.employer == Some(bank))
            .map(|citizen| citizen.wage_today)
            .sum();
        let (lent, founding_lent) = self.lent();

        let costs = &mut self.bank_costs;
        let follow =
            |average: &mut f64, today: f64| *average += (today - *average) / BANK_COST_DAYS;
        follow(&mut costs.interest, interest);
        follow(&mut costs.wages, wages);
        follow(&mut costs.losses, std::mem::take(&mut costs.lost_today));
        follow(
            &mut costs.founding_losses,
            std::mem::take(&mut costs.founding_lost_today),
        );
        follow(&mut costs.lent, lent);
        follow(&mut costs.founding_lent, founding_lent);
        if self.day < DAYS_PER_YEAR || costs.lent <= 0.0 {
            return;
        }

        let paid = costs.interest + costs.wages + costs.losses;
        self.rates.bank = paid * year / costs.lent * MIN_MARGIN;
        let founding_losses = if costs.founding_lent > 0.0 {
            costs.founding_losses * year / costs.founding_lent * MIN_MARGIN
        } else {
            0.0
        };
        self.rates.founding = self.rates.bank + founding_losses;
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
    use crate::world::people::Gender;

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
            founding: 0.10,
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
    fn the_bank_lends_while_instalments_and_interest_stay_under_35_percent_of_sales() {
        let mut nation = nation_with_bank(); // the bakery sells 10 a day; the bank asks 10 %

        // 3.5 a day at most: each unit lent costs 1/365 a day, and 0.1/365 of interest
        assert!((nation.lend(0, 2_000.0) - 3.5 * 365.0 / 1.1).abs() < 1e-9);
        assert!(nation.lend(0, 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_loan_keeps_the_rate_of_the_day_it_was_taken() {
        let mut nation = nation_with_bank(); // the bank asks 10 %
        nation.lend(0, 36.5);
        nation.rates.bank = 0.5; // then 50 %
        nation.lend(0, 36.5);
        assert_eq!(nation.companies[0].loans[0].rate, 0.10);
        assert_eq!(nation.companies[0].loans[1].rate, 0.5);

        nation.pay_interest();

        // A day at 10 % on the first, at 50 % on the second: 0.01 + 0.05
        let bank = nation.companies[1].bank_account.balance;
        let paid_to_the_central_bank = 73.0 * 0.05 / 365.0;
        assert!((bank - (COMPANY_START_MONEY + 0.06 - paid_to_the_central_bank)).abs() < 1e-9);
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
    fn a_company_that_cannot_pay_back_in_ten_years_goes_bankrupt_and_the_bank_bears_the_loss() {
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
        assert_eq!(nation.debts_written_off, 60.0);

        // The bank still owes the central bank what it lent, and counts the loss
        assert_eq!(nation.companies[1].debt, 60.0);
        assert_eq!(nation.bank_own_debt(), 60.0);
        assert_eq!(nation.bank_costs.lost_today, 60.0);

        // It pays it back from its spare money: the money lent disappears at last
        nation.day = 2;
        nation.repay_debts();
        assert!(nation.companies[1].debt.abs() < 1e-9);
        assert!((nation.money_destroyed - 60.0).abs() < 1e-9);
    }

    #[test]
    fn the_bank_keeps_the_interest_paid_late_and_passes_on_what_was_lent() {
        let mut nation = nation_with_bank();
        nation.lend(0, 36.5);
        nation.companies[0].bank_account.balance = 0.0;
        nation.pay_interest(); // 0.01 the bakery cannot pay: added to its loan
        let loan = &nation.companies[0].loans[0];
        assert!((loan.left - 36.51).abs() < 1e-9);
        assert_eq!(loan.lent, 36.5);

        nation.companies[0].bank_account.balance = 1_000.0;
        nation.day = 1;
        nation.repay_debts(); // it pays everything back

        // The 0.01 of interest go to the bank, which paid 0.005 to the central bank; the
        // 36.5 lent go back to the central bank and disappear
        assert!(nation.companies[0].loans.is_empty());
        let bank = nation.companies[1].bank_account.balance;
        assert!((bank - (COMPANY_START_MONEY - 0.005 + 0.01)).abs() < 1e-9);
        assert!(nation.companies[1].debt.abs() < 1e-9);
        assert!((nation.money_destroyed - 36.505).abs() < 1e-9);
    }

    #[test]
    fn the_first_year_the_bank_keeps_its_starting_rates() {
        let mut nation = nation_with_bank();
        nation.lend(0, 100.0);
        nation.day = DAYS_PER_YEAR - 1;
        nation.set_bank_rates();
        assert_eq!(nation.rates.bank, 0.10);
        assert_eq!(nation.rates.founding, 0.10);
    }

    #[test]
    fn after_a_year_the_bank_asks_what_lending_costs_it_and_a_fifth_more() {
        let mut nation = nation_with_bank(); // the central bank lends at 5 %
        nation.lend(0, 1_000.0);
        nation.lend_to_found(0, 500.0, 1);
        nation.add_citizen(30, Gender::Female); // the banker, paid 1 a day
        nation.citizens[0].employer = Some(1);
        nation.citizens[0].wage_today = 1.0;
        // Over the past year, each day: the same interest, wage and loans as today; 0.1
        // lost on loans for wages or inputs, and 0.2 on founding loans
        nation.bank_costs = BankCosts {
            interest: 1_500.0 * 0.05 / 365.0,
            wages: 1.0,
            losses: 0.1,
            founding_losses: 0.2,
            lent: 1_500.0,
            founding_lent: 500.0,
            lost_today: 0.1,
            founding_lost_today: 0.2,
        };
        nation.day = DAYS_PER_YEAR;
        nation.set_bank_rates();

        // A year costs 75 of interest, 365 of wages and 36.5 of losses, for 1 500 lent;
        // founding loans also pay the 73 they lost, for 500 lent on them
        let bank = (75.0 + 365.0 + 36.5) / 1_500.0 * 1.2;
        assert!((nation.rates.bank - bank).abs() < 1e-9);
        assert!((nation.rates.founding - (bank + 73.0 / 500.0 * 1.2)).abs() < 1e-9);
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
