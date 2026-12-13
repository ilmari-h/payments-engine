
### Assumptions

- Disputes are for deposits only.

- After an account is locked it prevents these user actions: withdrawals and deposits.

- Account balance can go negative if a chargeback occurs on a deposit that was already withdrawn. Use case:
    1. stolen card used to deposit to platform: balance $10
    2. stolen card does some trade and withdraws balance: balance $0
    3. card owner disputes the deposit, balance $-10
    4. credit card company does chargeback: user gets their $10 back from the platform, balance $-10, account locked and loss is recorded 

