use std::collections::HashMap;

use rust_decimal::Decimal;

use crate::{Account, transactions::{Transaction, TxHistoryEntry}};

pub struct Deposit {
    pub transaction: u32,
    pub client: u16,
    pub amount: Decimal
}

impl Transaction for Deposit {

    fn run(
        &self,
        ledger: &mut HashMap<u16, crate::Account>,
        tx_history: &mut HashMap<u32, TxHistoryEntry>
    ) -> Result<(), anyhow::Error> {
        if tx_history.contains_key(&self.transaction) {
            anyhow::bail!("transaction {} already processed", self.transaction);
        }
        let account: &mut Account = ledger.get_mut(&self.client)
            .ok_or(anyhow::anyhow!("client {} has no account", self.client))?;
        if account.locked {
            anyhow::bail!("client {} account is locked", self.client);
        }
        account.available = account.available.checked_add(self.amount)
            .ok_or(anyhow::anyhow!("overflow"))?;
        Ok(())
    }
}