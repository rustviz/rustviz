struct Account {
    owner: String,
    balance: i64,
}

fn settle(account: &mut Account, amount: i64) {
    let balance = &mut account.balance;
    if *balance >= amount {
        *balance -= amount;
    } else {
        println!("{} cannot pay", account.owner);
    }
    println!("{}", account.balance);
}
