// Transaction inputs

use std::io;

use anyhow::anyhow;
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::amount::NonNegativeAmount;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxType {
    Deposit,
    Withdrawal,
    Dispute,
    Resolve,
    Chargeback,
}

// a line in the input csv
#[derive(Debug, Deserialize)]
pub struct CsvRow {
    #[serde(rename = "type")]
    pub tx_type: TxType,
    pub client: u16,
    pub tx: u32,
    pub amount: Option<NonNegativeAmount>,
}

pub fn read_records<R: io::Read>(
    reader: &mut csv::Reader<R>,
) -> impl Iterator<Item = Result<TxRecord, anyhow::Error>> + '_ {
    reader
        .deserialize::<CsvRow>()
        .map(|row| TxRecord::try_from(row?))
}

#[derive(Debug, Clone)]
pub enum TxRecord {
    Deposit {
        client: u16,
        tx: u32,
        amount: NonNegativeAmount,
    },
    Withdrawal {
        client: u16,
        tx: u32,
        amount: NonNegativeAmount,
    },
    Dispute {
        client: u16,
        tx: u32,
    },
    Resolve {
        client: u16,
        tx: u32,
    },
    Chargeback {
        client: u16,
        tx: u32,
    },
}


impl TxRecord {
    pub fn get_deposit_amount(&self) -> Option<Decimal> {
        match self {
            TxRecord::Deposit { amount, .. } => Some(amount.value()),
            _ => None,
        }
    }

    pub fn get_client(&self) -> u16 {
        match self {
            TxRecord::Withdrawal { client, .. } => *client,
            TxRecord::Deposit { client, .. } => *client,
            TxRecord::Dispute { client, .. } => *client,
            TxRecord::Resolve { client, .. } => *client,
            TxRecord::Chargeback { client, .. } => *client,
        }
    }
    pub fn get_transaction_id(&self) -> u32 {
        match self {
            TxRecord::Withdrawal { tx, .. } => *tx,
            TxRecord::Deposit { tx, .. } => *tx,
            TxRecord::Dispute { tx, .. } => *tx,
            TxRecord::Resolve { tx, .. } => *tx,
            TxRecord::Chargeback { tx, .. } => *tx,
        }
    }
}

impl TryFrom<CsvRow> for TxRecord {
    type Error = anyhow::Error;

    fn try_from(row: CsvRow) -> Result<Self, Self::Error> {
        let CsvRow { tx_type, client, tx, amount } = row;
        let required_amount = || {
            amount.ok_or_else(|| anyhow!("transaction {tx} of type {tx_type:?} has no amount"))
        };
        // dispute, resolve and chargeback rows can carry an amount, it is ignored
        Ok(match tx_type {
            TxType::Deposit => TxRecord::Deposit { client, tx, amount: required_amount()? },
            TxType::Withdrawal => TxRecord::Withdrawal { client, tx, amount: required_amount()? },
            TxType::Dispute => TxRecord::Dispute { client, tx },
            TxType::Resolve => TxRecord::Resolve { client, tx },
            TxType::Chargeback => TxRecord::Chargeback { client, tx },
        })
    }
}
