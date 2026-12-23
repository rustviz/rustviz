struct Account {
    owner: String,
    balance: u32,
}

fn deposit(account: &mut Account, amount: u32) {
    account.balance += amount;
}

fn withdraw(account: &mut Account, amount: u32) -> Result<(), String> {
    if amount > account.balance {
        return Err(format!("{} has only {}", account.owner, account.balance));
    }
    account.balance -= amount;
    Ok(())
}

fn main() {
    let mut account = Account { owner: String::from("Noah"), balance: 20 };
    deposit(&mut account, 30);

    if let Err(message) = withdraw(&mut account, 80) {
        println!("Failed: {}", message);
    }
    println!("{} has {}", account.owner, account.balance);
}
