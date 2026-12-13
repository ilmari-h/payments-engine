use std::collections::HashMap;


use crate::{Account, transactions::{Transaction, TxHistoryEntry}};

pub struct Resolve {
    pub client: u16,
    pub transaction: u32
}

impl Transaction for Resolve {

    fn run(
        &self,
        ledger: &mut HashMap<u16, crate::Account>,
        tx_history: &mut HashMap<u32, TxHistoryEntry>
    ) -> Result<(), anyhow::Error> {
        let transaction = tx_history.get_mut(&self.transaction)
            .ok_or(anyhow::anyhow!("transaction {} not found", self.transaction))?;
        if transaction.reverted {
            anyhow::bail!("transaction already reverted")
        }
        if !transaction.disputed {
            anyhow::bail!("transaction not disputed")
        }

        let transaction_owner = transaction.content.get_client();
        if transaction_owner != self.client {
            anyhow::bail!("transaction owned by different client")
        }
        let held_amount = transaction.content.get_deposit_amount()
            // Shouldnt happen, we should never mark a non-deposit disputable
            .ok_or(anyhow::anyhow!("transaction is not a deposit, can't resolve"))?;

        let account: &mut Account= ledger.get_mut(&self.client)
            .ok_or(anyhow::anyhow!("client {} has no account",self.client))?;

        let held_after = account.held.checked_sub(held_amount).ok_or(anyhow::anyhow!("overflow"))?;
        if held_after.is_sign_negative() {
            // Likewise shouldnt really happen, catch anyway to detect anomalies
            anyhow::bail!("held becomes negative");
        }
        let available_after = account.available.checked_add(held_amount).ok_or(anyhow::anyhow!("overflow"))?;
        account.available = available_after;
        account.held = held_after;
        transaction.disputed = false;
        Ok(())
    }
}