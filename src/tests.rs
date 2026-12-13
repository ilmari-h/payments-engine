use std::collections::HashMap;
use std::str::FromStr;

use csv::{ReaderBuilder, Trim};
use rust_decimal::Decimal;

use crate::transactions::TxHistoryEntry;
use crate::tx_record::{TxRecord, read_records};
use crate::{Account, process_records};

struct Outcome {
    ledger: HashMap<u16, Account>,
    history: HashMap<u32, TxHistoryEntry>,
    errors: Vec<String>,
}

fn run(records: Vec<Result<TxRecord, String>>) -> Outcome {
    let mut ledger = HashMap::new();
    let mut history = HashMap::new();
    let mut warnings = Vec::new();
    process_records(records, &mut ledger, &mut history, &mut warnings).unwrap();
    Outcome { ledger, history, errors: warning_lines(warnings) }
}

fn run_csv(input: &str) -> Outcome {
    let mut reader = ReaderBuilder::new()
        .trim(Trim::All)
        .from_reader(input.as_bytes());
    let mut ledger = HashMap::new();
    let mut history = HashMap::new();
    let mut warnings = Vec::new();
    process_records(read_records(&mut reader), &mut ledger, &mut history, &mut warnings).unwrap();
    Outcome { ledger, history, errors: warning_lines(warnings) }
}

fn warning_lines(warnings: Vec<u8>) -> Vec<String> {
    String::from_utf8(warnings)
        .unwrap()
        .lines()
        .map(|line| {
            line.strip_prefix("WARN rejected: ")
                .unwrap_or_else(|| panic!("unexpected warning format: {line:?}"))
                .to_string()
        })
        .collect()
}

fn dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn deposit(client: u16, tx: u32, amount: &str) -> Result<TxRecord, String> {
    Ok(TxRecord::Deposit { client, tx, amount: amount.parse().unwrap() })
}

fn withdrawal(client: u16, tx: u32, amount: &str) -> Result<TxRecord, String> {
    Ok(TxRecord::Withdrawal { client, tx, amount: amount.parse().unwrap() })
}

fn dispute(client: u16, tx: u32) -> Result<TxRecord, String> {
    Ok(TxRecord::Dispute { client, tx })
}

fn resolve(client: u16, tx: u32) -> Result<TxRecord, String> {
    Ok(TxRecord::Resolve { client, tx })
}

fn chargeback(client: u16, tx: u32) -> Result<TxRecord, String> {
    Ok(TxRecord::Chargeback { client, tx })
}

impl Outcome {
    fn assert_account(&self, client: u16, available: &str, held: &str, locked: bool) {
        let account = self
            .ledger
            .get(&client)
            .unwrap_or_else(|| panic!("client {client} missing from ledger"));
        assert_eq!(account.available, dec(available), "client {client} available");
        assert_eq!(account.held, dec(held), "client {client} held");
        assert_eq!(account.locked, locked, "client {client} locked");
    }

    fn assert_errors(&self, expected: &[&str]) {
        assert_eq!(self.errors, expected);
    }

    fn assert_not_in_history(&self, tx: u32) {
        assert!(!self.history.contains_key(&tx), "tx {tx} must not be in history");
    }

    fn assert_deposit_in_history(&self, tx: u32, disputed: bool, reverted: bool) {
        let entry = self
            .history
            .get(&tx)
            .unwrap_or_else(|| panic!("tx {tx} missing from history"));
        assert!(
            matches!(entry.content, TxRecord::Deposit { .. }),
            "tx {tx} in history is {:?}, expected a deposit",
            entry.content
        );
        assert_eq!(entry.disputed, disputed, "tx {tx} disputed");
        assert_eq!(entry.reverted, reverted, "tx {tx} reverted");
    }
}

// ---- withdrawals ----

#[test]
fn withdraw_from_nonexistent_account() {
    let out = run(vec![withdrawal(1, 1, "1.0")]);
    out.assert_errors(&["withdraw exceeds available balance"]);
    out.assert_account(1, "0", "0", false);
    out.assert_not_in_history(1);
}

#[test]
fn withdraw_from_empty_balance() {
    let out = run(vec![deposit(1, 1, "1.0"), withdrawal(1, 2, "1.0"), withdrawal(1, 3, "0.0001")]);
    out.assert_errors(&["withdraw exceeds available balance"]);
    out.assert_account(1, "0", "0", false);
    out.assert_not_in_history(3);
}

#[test]
fn withdraw_more_than_available() {
    let out = run(vec![deposit(1, 1, "5.0"), withdrawal(1, 2, "5.0001")]);
    out.assert_errors(&["withdraw exceeds available balance"]);
    out.assert_account(1, "5.0", "0", false);
    out.assert_not_in_history(2);
}

#[test]
fn withdraw_held_funds() {
    let out = run(vec![deposit(1, 1, "10"), dispute(1, 1), withdrawal(1, 2, "1")]);
    out.assert_errors(&["withdraw exceeds available balance"]);
    out.assert_account(1, "0", "10", false);
    out.assert_not_in_history(2);
}

#[test]
fn withdraw_from_other_clients_balance() {
    let out = run(vec![deposit(1, 1, "10"), withdrawal(2, 2, "1")]);
    out.assert_errors(&["withdraw exceeds available balance"]);
    out.assert_account(1, "10", "0", false);
    out.assert_account(2, "0", "0", false);
    out.assert_not_in_history(2);
}

// ---- duplicate transaction ids ----

#[test]
fn duplicate_deposit_tx_id() {
    let out = run(vec![deposit(1, 1, "1.0"), deposit(1, 1, "2.0")]);
    out.assert_errors(&["transaction 1 already processed"]);
    out.assert_account(1, "1.0", "0", false);
    assert_eq!(out.history[&1].content.get_deposit_amount(), Some(dec("1.0")));
}

#[test]
fn duplicate_deposit_tx_id_other_client() {
    let out = run(vec![deposit(1, 1, "1.0"), deposit(2, 1, "2.0")]);
    out.assert_errors(&["transaction 1 already processed"]);
    out.assert_account(1, "1.0", "0", false);
    assert_eq!(out.history[&1].content.get_client(), 1);
    out.assert_account(2, "0", "0", false);
}

#[test]
fn withdrawal_reuses_deposit_tx_id() {
    let out = run(vec![deposit(1, 1, "5.0"), withdrawal(1, 1, "2.0")]);
    out.assert_errors(&["transaction 1 already processed"]);
    out.assert_account(1, "5.0", "0", false);
    out.assert_deposit_in_history(1, false, false);
}

// ---- disputes ----

#[test]
fn dispute_unknown_tx() {
    let out = run(vec![deposit(1, 1, "1.0"), dispute(1, 9)]);
    out.assert_errors(&["transaction 9 not found"]);
    out.assert_account(1, "1.0", "0", false);
    out.assert_not_in_history(9);
}

#[test]
fn dispute_withdrawal() {
    let out = run(vec![deposit(1, 1, "5.0"), withdrawal(1, 2, "2.0"), dispute(1, 2)]);
    out.assert_errors(&["transaction is not a deposit, not disputable"]);
    out.assert_account(1, "3.0", "0", false);
    assert!(!out.history[&2].disputed);
}

#[test]
fn dispute_other_clients_tx() {
    let out = run(vec![deposit(1, 1, "5.0"), deposit(2, 2, "1.0"), dispute(2, 1)]);
    out.assert_errors(&["transaction owned by different client"]);
    out.assert_account(1, "5.0", "0", false);
    out.assert_account(2, "1.0", "0", false);
    out.assert_deposit_in_history(1, false, false);
}

#[test]
fn dispute_keeps_deposit_in_history() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1)]);
    out.assert_errors(&[]);
    out.assert_account(1, "0", "5.0", false);
    out.assert_deposit_in_history(1, true, false);
}

#[test]
fn double_dispute() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1), dispute(1, 1)]);
    out.assert_errors(&["transaction already disputed"]);
    out.assert_account(1, "0", "5.0", false);
    out.assert_deposit_in_history(1, true, false);
}

#[test]
fn dispute_after_funds_withdrawn() {
    let out = run(vec![deposit(1, 1, "5.0"), withdrawal(1, 2, "4.0"), dispute(1, 1)]);
    out.assert_errors(&[]);
    out.assert_account(1, "-4.0", "5.0", false);
    out.assert_deposit_in_history(1, true, false);
}

#[test]
fn chargeback_after_funds_withdrawn() {
    let out = run(vec![
        deposit(1, 1, "5.0"),
        withdrawal(1, 2, "4.0"),
        dispute(1, 1),
        chargeback(1, 1),
    ]);
    out.assert_errors(&[]);
    out.assert_account(1, "-4.0", "0", true);
    out.assert_deposit_in_history(1, true, true);
}

// ---- resolves ----

#[test]
fn resolve_unknown_tx() {
    let out = run(vec![deposit(1, 1, "1.0"), resolve(1, 9)]);
    out.assert_errors(&["transaction 9 not found"]);
    out.assert_account(1, "1.0", "0", false);
}

#[test]
fn resolve_undisputed_tx() {
    let out = run(vec![deposit(1, 1, "1.0"), resolve(1, 1)]);
    out.assert_errors(&["transaction not disputed"]);
    out.assert_account(1, "1.0", "0", false);
    out.assert_deposit_in_history(1, false, false);
}

#[test]
fn dispute_then_resolve() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1), resolve(1, 1)]);
    out.assert_errors(&[]);
    out.assert_account(1, "5.0", "0", false);
    out.assert_deposit_in_history(1, false, false);
}

#[test]
fn double_resolve() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1), resolve(1, 1), resolve(1, 1)]);
    out.assert_errors(&["transaction not disputed"]);
    out.assert_account(1, "5.0", "0", false);
    out.assert_deposit_in_history(1, false, false);
}

#[test]
fn resolve_by_other_client() {
    let out = run(vec![deposit(1, 1, "5.0"), deposit(2, 2, "1.0"), dispute(1, 1), resolve(2, 1)]);
    out.assert_errors(&["transaction owned by different client"]);
    out.assert_account(1, "0", "5.0", false);
    out.assert_deposit_in_history(1, true, false);
}

#[test]
fn redispute_after_resolve() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1), resolve(1, 1), dispute(1, 1)]);
    out.assert_errors(&[]);
    out.assert_account(1, "0", "5.0", false);
    out.assert_deposit_in_history(1, true, false);
}

// ---- chargebacks ----

#[test]
fn chargeback_undisputed_tx() {
    let out = run(vec![deposit(1, 1, "5.0"), chargeback(1, 1)]);
    out.assert_errors(&["transaction not disputed"]);
    out.assert_account(1, "5.0", "0", false);
    out.assert_deposit_in_history(1, false, false);
}

#[test]
fn chargeback_unknown_tx() {
    let out = run(vec![deposit(1, 1, "5.0"), chargeback(1, 9)]);
    out.assert_errors(&["transaction 9 not found"]);
    out.assert_account(1, "5.0", "0", false);
}

#[test]
fn chargeback_locks_account() {
    let out = run(vec![deposit(1, 1, "5.0"), deposit(1, 2, "1.0"), dispute(1, 1), chargeback(1, 1)]);
    out.assert_errors(&[]);
    out.assert_account(1, "1.0", "0", true);
    out.assert_deposit_in_history(1, true, true);
}

#[test]
fn double_chargeback() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1), chargeback(1, 1), chargeback(1, 1)]);
    out.assert_errors(&["transaction already reverted"]);
    out.assert_account(1, "0", "0", true);
    out.assert_deposit_in_history(1, true, true);
}

#[test]
fn chargeback_by_other_client() {
    let out = run(vec![deposit(1, 1, "5.0"), deposit(2, 2, "1.0"), dispute(1, 1), chargeback(2, 1)]);
    out.assert_errors(&["transaction owned by different client"]);
    out.assert_account(1, "0", "5.0", false);
    out.assert_account(2, "1.0", "0", false);
    out.assert_deposit_in_history(1, true, false);
}

#[test]
fn resolve_after_chargeback() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1), chargeback(1, 1), resolve(1, 1)]);
    out.assert_errors(&["transaction already reverted"]);
    out.assert_account(1, "0", "0", true);
    out.assert_deposit_in_history(1, true, true);
}

#[test]
fn resolve_after_chargeback_with_other_funds_held() {
    let out = run(vec![
        deposit(1, 1, "5.0"),
        deposit(1, 2, "5.0"),
        dispute(1, 1),
        dispute(1, 2),
        chargeback(1, 1),
        resolve(1, 1),
    ]);
    out.assert_errors(&["transaction already reverted"]);
    out.assert_account(1, "0", "5.0", true);
    out.assert_deposit_in_history(1, true, true);
    out.assert_deposit_in_history(2, true, false);
}

#[test]
fn dispute_after_chargeback() {
    let out = run(vec![deposit(1, 1, "5.0"), dispute(1, 1), chargeback(1, 1), dispute(1, 1)]);
    out.assert_errors(&["transaction already reverted"]);
    out.assert_account(1, "0", "0", true);
    out.assert_deposit_in_history(1, true, true);
}

#[test]
fn locked_account_rejects_deposit_and_withdrawal() {
    let out = run(vec![
        deposit(1, 1, "5.0"),
        deposit(1, 2, "3.0"),
        dispute(1, 1),
        chargeback(1, 1),
        deposit(1, 3, "1.0"),
        withdrawal(1, 4, "1.0"),
    ]);
    out.assert_errors(&["client 1 account is locked", "client 1 account is locked"]);
    out.assert_account(1, "3.0", "0", true);
    out.assert_not_in_history(3);
    out.assert_not_in_history(4);
}

#[test]
fn locked_account_accepts_dispute_and_resolve() {
    let out = run(vec![
        deposit(1, 1, "5.0"),
        deposit(1, 2, "3.0"),
        dispute(1, 1),
        chargeback(1, 1),
        dispute(1, 2),
        resolve(1, 2),
    ]);
    out.assert_errors(&[]);
    out.assert_account(1, "3.0", "0", true);
    out.assert_deposit_in_history(2, false, false);
}

#[test]
fn locked_account_accepts_second_chargeback() {
    let out = run(vec![
        deposit(1, 1, "5.0"),
        deposit(1, 2, "3.0"),
        dispute(1, 1),
        dispute(1, 2),
        chargeback(1, 1),
        chargeback(1, 2),
    ]);
    out.assert_errors(&[]);
    out.assert_account(1, "0", "0", true);
    out.assert_deposit_in_history(1, true, true);
    out.assert_deposit_in_history(2, true, true);
}

#[test]
fn chargeback_on_one_client_does_not_lock_another() {
    let out = run(vec![
        deposit(1, 1, "5.0"),
        deposit(2, 2, "5.0"),
        dispute(1, 1),
        chargeback(1, 1),
        withdrawal(2, 3, "1.0"),
    ]);
    out.assert_errors(&[]);
    out.assert_account(1, "0", "0", true);
    out.assert_account(2, "4.0", "0", false);
}

// ---- input parsing ----

#[test]
fn bad_record_does_not_stop_processing() {
    let out = run(vec![deposit(1, 1, "1.0"), Err("bad line".to_string()), deposit(1, 2, "2.0")]);
    out.assert_errors(&["bad line"]);
    out.assert_account(1, "3.0", "0", false);
}

#[test]
fn csv_valid_input_with_whitespace_and_precision() {
    let out = run_csv(
        "type, client, tx, amount
deposit, 1, 1, 1.2345
deposit, 2, 2, 2
withdrawal, 1, 3, 0.2345
dispute, 2, 2,
",
    );
    out.assert_errors(&[]);
    out.assert_account(1, "1.0", "0", false);
    out.assert_account(2, "0", "2", false);
}

#[test]
fn csv_negative_amount() {
    let out = run_csv(
        "type,client,tx,amount
deposit,1,1,-1.0
",
    );
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    assert!(out.errors[0].contains("amount is negative"), "{:?}", out.errors);
    assert!(out.ledger.is_empty());
    out.assert_not_in_history(1);
}

#[test]
fn csv_negative_withdrawal_does_not_credit() {
    let out = run_csv(
        "type,client,tx,amount
deposit,1,1,1.0
withdrawal,1,2,-5.0
",
    );
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    assert!(out.errors[0].contains("amount is negative"), "{:?}", out.errors);
    out.assert_account(1, "1.0", "0", false);
    out.assert_not_in_history(2);
}

#[test]
fn csv_too_many_decimals() {
    let out = run_csv(
        "type,client,tx,amount
deposit,1,1,1.00001
",
    );
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    assert!(
        out.errors[0].contains("has more than 4 digits after the decimal point"),
        "{:?}",
        out.errors
    );
    assert!(out.ledger.is_empty());
    out.assert_not_in_history(1);
}

#[test]
fn csv_non_numeric_amount() {
    let out = run_csv(
        "type,client,tx,amount
deposit,1,1,abc
",
    );
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    assert!(out.errors[0].contains("invalid amount"), "{:?}", out.errors);
    assert!(out.ledger.is_empty());
    out.assert_not_in_history(1);
}

#[test]
fn csv_deposit_missing_amount() {
    let out = run_csv(
        "type,client,tx,amount
deposit,1,1,
",
    );
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    assert!(out.ledger.is_empty());
    out.assert_not_in_history(1);
}

#[test]
fn csv_unknown_type() {
    let out = run_csv(
        "type,client,tx,amount
transfer,1,1,1.0
deposit,1,2,1.0
",
    );
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    out.assert_account(1, "1.0", "0", false);
}

// ---- overflow ----

// Decimal::MAX
const MAX: &str = "79228162514264337593543950335";

#[test]
fn deposit_overflow_is_rejected() {
    let out = run(vec![deposit(1, 1, MAX), deposit(1, 2, "1")]);
    out.assert_errors(&["overflow"]);
    out.assert_account(1, MAX, "0", false);
    out.assert_not_in_history(2);
}

#[test]
fn dispute_held_overflow_is_rejected() {
    let out = run(vec![
        deposit(1, 1, MAX),
        dispute(1, 1),
        deposit(1, 2, "1"),
        dispute(1, 2),
    ]);
    out.assert_errors(&["overflow"]);
    out.assert_account(1, "1", MAX, false);
    out.assert_deposit_in_history(2, false, false);
}

#[test]
fn csv_amount_too_large() {
    let out = run_csv(
        "type,client,tx,amount
deposit,1,1,79228162514264337593543950336
",
    );
    assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
    assert!(out.errors[0].contains("invalid amount"), "{:?}", out.errors);
    assert!(out.ledger.is_empty());
    out.assert_not_in_history(1);
}

#[test]
fn duplicate_withdrawal_tx_id_unknown_client() {
    let out = run(vec![deposit(1, 1, "1.0"), withdrawal(2, 1, "1.0")]);
    out.assert_errors(&["transaction 1 already processed"]);
    out.assert_account(2, "0", "0", false);
}
