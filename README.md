
### Assumptions

- Disputes are for deposits only.

- After an account is locked it prevents these user actions: withdrawals and deposits, further disputes can still be done, resolved and charged back.

- Every appeared client in the input stream is given an account in the output, regardless if the transaction is ran successfully
    - Thinking here is that we trust the input to show only clients that do exist on our platform 
    - Initializing empty accounts seems to be what the spec might expect in this case, so this is to hopefully please the automatic tests

- Account balance can go negative if a chargeback occurs on a deposit that was already withdrawn. Use case:
    1. stolen card used to deposit to platform: balance `$10`
    2. stolen card does some trade and withdraws balance: balance `$0`
    3. card owner disputes the deposit, balance `$-10`
    4. credit card company does chargeback: user gets their `$10` back from the platform, balance `$-10`, account locked and loss is recorded 

- Numbers with with more than 4 digits after decimal point are rejected as per spec
    - this includes e.g. 1.00000, we don't interpret this as 1.0000, but treat the row as faulty

### Design choices

I use serde to enforce correctness of inputs and outputs at the boundaries. Deserialization and serialization in `src/tx_record.rs` and created one custom type `Amount` for ensuring amounts have correct decimal precision and are not negative (`NonNegativeAmount`) in `src/amount.rs`.

Internally, the implementation uses `Decimal` for balance arithmetic. I thought of converting input decimals to integers and doing integer math, converting back to decimal representation before output, but this seemed like over-engineering and I wanted to spare the reader from that.
Decimals should be safe so long as no higher precision numbers slip into the system, which the `Amount` struct being used for deserialization, should enforce.

The most important part of the implementation is in the `Transaction` trait and its implementations inside `src/transactions`.
Each transaction type implements this trait in its own file in that directory.
There is a sort of contract definition for the implementor to abide by documented in the comment of `Transaction::run`.

```rs
pub trait Transaction {

    /// Attempt to run an instruction against the latest ledger state and successfully executed, past transactions.
    /// Only mutates `ledger` when returns `Ok`
    /// Only mutates `disputed` and `reverted` fields in `tx_history`, never transaction content.
    fn run(
        &self,
        ledger: &mut HashMap<u16, crate::Account>,
        tx_history: &mut HashMap<u32, TxHistoryEntry>
    ) -> Result<(), Error>;
}
```

Basically, the implementations are not allowed to mutate the mutable references to `ledger` and `tx_history` unless they return `Ok`.
This I could've done a better job of enforcing by splitting the `run` into 2 different functions: 1 that checks if the transaction can complete and returns its effect. And another function that commits the effect of the transaction into `ledger` and `tx_history`. Then `run` could've only had immutable references as inputs. This again felt like over-engineering so I went with the 1 function that takes `mutable` references and implementations make sure to only mutate if return type is `Ok`.

Errors are handled by logging a warning and simply ignoring the transaction and moving to next one in line (as stated above, only `Ok` transactions write the ledger).
This includes bad input. If a row in the CSV contains nonsense, we just ignore it and proceed to next one without halting the program.

Input is read as a stream from the CSV file. The core processing function `process_records` in `src/main.rs` takes any iterable instead of assuming a stream or a file input, so the implementation could be adjusted to read any other type of input.

### AI use

Agent conversation logs are in the `ai-chats` folder. There is additionally a script `render-logs.sh` that I asked Claude to produce to reformat and remove internal context from the raw log files.

Additionally the test cases in `tests.rs` are mostly AI generated.

Also, sample.csv was generated with following prompt to Claude: ```make the sample csv more complicated and combine in it various interesting scenarios from our tests, then manually check that the output looks correct after running it```
