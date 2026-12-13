mod amount;
mod tx_record;
mod transactions;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, env, io, path::PathBuf};

use anyhow::{Context, Result, bail};
use csv::{ReaderBuilder, Trim, Writer};
use rust_decimal::Decimal;
use serde::Serialize;

use crate::amount::Amount;
use crate::transactions::{Transaction, TxHistoryEntry};
use crate::tx_record::{TxRecord, read_records};

// a line in the output csv
#[derive(Serialize)]
struct LedgerEntry {
    client: u16,
    available: Amount,
    held: Amount,
    total: Amount,
    locked: bool
}

// account bookkeeping internally while processing
#[derive(Default)]
struct Account {
    available: Decimal,
    held: Decimal,
    locked: bool
}

fn process_records<I, E>(
    records: I,
    ledger: &mut HashMap<u16, Account>,
    transaction_history: &mut HashMap<u32, TxHistoryEntry>,
    warnings: &mut impl io::Write,
) -> io::Result<()>
where
    I: IntoIterator<Item = std::result::Result<TxRecord, E>>,
    E: std::fmt::Display,
{
    for result in records {
        match result {
            Ok(record) => {

                // Ensure client exists
                ledger.entry(record.get_client()).or_default();

                let transaction: &dyn Transaction = match record {
                    TxRecord::Deposit { client, tx, amount: Amount(amount) } => {
                        &transactions::Deposit{
                            transaction: tx,
                            client: client,
                            amount: amount,
                        }
                    },
                    TxRecord::Withdrawal { client, tx, amount: Amount(amount) } => {
                        &transactions::Withdrawal { transaction: tx, client: client, amount: amount }
                    },
                    TxRecord::Dispute { client, tx } => {
                       &transactions::Dispute { client: client, transaction: tx }
                    },
                    TxRecord::Resolve { client, tx } => {
                        &transactions::Resolve { client: client, transaction: tx }
                    },

                    TxRecord::Chargeback { client, tx } => {
                        &transactions::Chargeback { client: client, transaction: tx }
                    }
                };
                if let Err(err) = transaction.run(ledger, transaction_history) {
                    // Errored transactions are just ignored, we don't do anything
                    // We would write these to a log in a real system
                    writeln!(warnings, "WARN rejected: {err:#}")?;
                } else {
                    // Transaction executed successfully, write it into history if its a withdraw or deposit
                    match record {
                        TxRecord::Deposit {  .. } | TxRecord::Withdrawal { .. } => {
                            transaction_history.insert(record.get_transaction_id(), TxHistoryEntry::new(record));
                        }
                        _ => ()
                    };
                }
            }

            // We treat an invalid line in the input same as a rejected transaction, it's just ignored
            Err(error) => writeln!(warnings, "WARN rejected: {error:#}")?,
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let (Some(path), None) = (args.next().map(PathBuf::from), args.next()) else {
        bail!("usage: cargo run -- <input.csv>");
    };

    // Current state of the accounts stored here while processing
    // and once processed this is the final output 
    let mut ledger: HashMap<u16, Account>  = HashMap::new();

    // Current state of the processed transactions that ran successfully
    let mut transaction_history: HashMap<u32, TxHistoryEntry>  = HashMap::new();

    let mut reader = ReaderBuilder::new()
        .trim(Trim::All)
        .flexible(true)
        .from_path(&path)
        .with_context(|| format!("cannot open {}", path.display()))?;

    process_records(read_records(&mut reader), &mut ledger, &mut transaction_history, &mut io::stderr())
        .context("cannot write warnings to stderr")?;

    // Write output
    let mut writer = Writer::from_writer(io::stdout());
    for (client, record) in &ledger {
        writer.serialize(LedgerEntry{
            client: *client,
            available: Amount(record.available),
            held: Amount(record.held),
            total: Amount(record.held.checked_add(record.available)
                .with_context(|| format!("client {client} total overflows"))?),
            locked: record.locked
        })?;
    }
    writer.flush().context("cannot flush stdout")?;

    Ok(())
}
