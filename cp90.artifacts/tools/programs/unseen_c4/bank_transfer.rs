#[derive(Debug)]
struct Account {
    id: u32,
    balance: u32,
}

fn transfer(from: &mut Account, to: &mut Account, amount: u32) -> Result<(), String> {
    if amount == 0 {
        return Err("Nothing to transfer".to_string());
    }
    if from.balance < amount {
        return Err(format!("Account {} has not enough money", from.id));
    }
    from.balance -= amount;
    to.balance += amount;
    Ok(())
}

fn main() {
    let mut savings = Account { id: 1, balance: 300 };
    let mut checking = Account { id: 2, balance: 20 };

    if let Err(message) = transfer(&mut savings, &mut checking, 120) {
        println!("{}", message);
    }
    if let Err(message) = transfer(&mut checking, &mut savings, 900) {
        println!("{}", message);
    }
    println!("{:?} {:?}", savings, checking);
}
