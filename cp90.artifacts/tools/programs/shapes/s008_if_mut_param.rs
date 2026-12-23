fn withdraw(balance: &mut u32, amount: u32) {
    if *balance >= amount {
        *balance -= amount;
    }
    println!("balance: {balance}");
}
