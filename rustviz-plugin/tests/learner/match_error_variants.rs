enum BankError {
    NoFunds { needed: u32 },
    Closed(String),
}

fn withdraw(balance: &mut u32, amount: u32) -> Result<u32, BankError> {
    if amount > *balance {
        return Err(BankError::NoFunds { needed: amount - *balance });
    }
    if amount == 0 {
        return Err(BankError::Closed(String::from("nothing to do")));
    }
    *balance -= amount;
    Ok(*balance)
}

fn main() {
    let mut balance = 50;
    let result = withdraw(&mut balance, 70);
    match result {
        Ok(left) => println!("{left} left"),
        Err(BankError::NoFunds { needed }) => println!("{needed} short"),
        Err(BankError::Closed(reason)) => println!("{reason}"),
    }
    balance += 1;
    println!("{balance}");
}
