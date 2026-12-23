fn withdraw(balance: &mut i32, amount: i32) -> bool {
    if amount <= 0 {
        return false;
    }
    if *balance < amount {
        println!("not enough money");
        return false;
    }
    *balance -= amount;
    true
}
