use std::str::FromStr;
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

pub const AMOUNT_DECIMAL_DIGITS: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Amount(pub Decimal);

impl FromStr for Amount {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let amount: Decimal = raw
            .parse()
            .map_err(|e| format!("invalid amount {raw:?}: {e}"))?;
        // we don't do `.normalize`` here and consider e.g. 1.000000 a faulty input
        if amount.scale() > AMOUNT_DECIMAL_DIGITS {
            return Err(format!("amount {amount} has more than {AMOUNT_DECIMAL_DIGITS} digits after the decimal point"))
        }
        Ok(Amount(amount))
    }
}

impl Serialize for Amount {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let a = &self.0;
        if a.normalize().scale() > AMOUNT_DECIMAL_DIGITS {
            // shouldn't happen with our arithmentic but enforcing this rule anyway
            return Err(ser::Error::custom(format!(
                "amount {a} has more than {AMOUNT_DECIMAL_DIGITS} digits after the decimal point"
            )));
        }
        s.collect_str(&format_args!("{a:.prec$}", prec = AMOUNT_DECIMAL_DIGITS as usize))
    }
}

// zero is allowed
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NonNegativeAmount(Amount);

impl NonNegativeAmount {
    pub fn value(self) -> Decimal {
        self.0.0
    }
}

impl FromStr for NonNegativeAmount {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let amount: Amount = raw.parse()?;
        if amount.0.is_sign_negative() {
            return Err("amount is negative".to_string())
        }
        Ok(NonNegativeAmount(amount))
    }
}

impl<'de> Deserialize<'de> for NonNegativeAmount {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        raw.trim().parse().map_err(de::Error::custom)
    }
}
