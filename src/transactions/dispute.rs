use std::collections::HashMap;


use crate::{Account, transactions::{Transaction, TxHistoryEntry}};

pub struct Dispute {
    pub client: u16,
    pub transaction: u32
}

impl Transaction for Dispute {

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
        if transaction.disputed {
            anyhow::bail!("transaction already disputed")
        }

        let transaction_owner = transaction.content.get_client();
        if transaction_owner != self.client {
            anyhow::bail!("transaction owned by different client")
        }
        let disputed_amount = transaction.content.get_deposit_amount()
            .ok_or(anyhow::anyhow!("transaction is not a deposit, not disputable"))?;

        let account: &mut Account= ledger.get_mut(&self.client)
            .ok_or(anyhow::anyhow!("client {} has no account",self.client))?;

        let available_after = account.available.checked_sub(disputed_amount).ok_or(anyhow::anyhow!("overflow"))?;
        if available_after.is_sign_negative() {
            anyhow::bail!("disputed amount already withdrawn");
        }
        let held_after = account.held.checked_add(disputed_amount).ok_or(anyhow::anyhow!("overflow"))?;
        account.available = available_after;
        account.held = held_after;
        transaction.disputed = true;
        Ok(())
    }
}