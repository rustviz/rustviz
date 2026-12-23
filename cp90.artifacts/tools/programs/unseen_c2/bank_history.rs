enum Transaction {
    Deposit(u32),
    Withdrawal(u32),
}

fn balance(history: &[Transaction]) -> Option<u32> {
    let mut balance: u32 = 0;
    for transaction in history {
        balance = match transaction {
            Transaction::Deposit(amount) => balance + amount,
            Transaction::Withdrawal(amount) => balance.checked_sub(*amount)?,
        };
    }
    Some(balance)
}

fn main() {
    let mut history = vec![Transaction::Deposit(200), Transaction::Withdrawal(50)];
    if let Some(amount) = balance(&history) {
        println!("Balance: {}", amount);
    }

    history.push(Transaction::Withdrawal(1000));
    let amount = balance(&history).unwrap_or(0);
    println!("Balance now: {}", amount);
}
