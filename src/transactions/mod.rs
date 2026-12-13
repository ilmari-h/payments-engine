// Transaction logic

use std::collections::HashMap;
use anyhow::Error;
use crate::tx_record::TxRecord;

mod deposit;
mod withdrawal;
mod dispute;
mod resolve;
mod chargeback;
pub use deposit::Deposit;
pub use withdrawal::Withdrawal;
pub use dispute::Dispute;
pub use resolve::Resolve;
pub use chargeback::Chargeback;

pub struct TxHistoryEntry {
    pub content: TxRecord,
    pub disputed: bool,
    pub reverted: bool,

}

impl TxHistoryEntry {
    pub fn new(record: TxRecord) -> Self {
        return Self { content: record, disputed: false, reverted: false }
    }
}

pub trait Transaction {

    /// Attempt to run an instruction against the latest ledger state and successfully executed, past transactions.
    /// Only mutates `ledger` when returns `Ok`, except that a deposit or withdrawal
    /// for an unknown client creates its empty account even when it fails on the balance.
    /// Only mutates `disputed` and `reverted` fields in `tx_history`, never transaction content.
    fn run(
        &self,
        ledger: &mut HashMap<u16, crate::Account>,
        tx_history: &mut HashMap<u32, TxHistoryEntry>
    ) -> Result<(), Error>;
}