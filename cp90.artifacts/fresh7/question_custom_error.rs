#[derive(Debug)]
enum OrderError {
    Empty,
    TooMany(u32),
}

fn check_amount(amount: u32) -> Result<u32, OrderError> {
    if amount == 0 {
        return Err(OrderError::Empty);
    }
    if amount > 100 {
        return Err(OrderError::TooMany(amount));
    }
    Ok(amount)
}

fn order(item: &str, amount: u32) -> Result<String, OrderError> {
    let amount = check_amount(amount)?;
    let message = format!("Ordered {} x {}", amount, item);
    Ok(message)
}

fn main() {
    for amount in [3, 0, 500] {
        match order("tea", amount) {
            Ok(message) => println!("{}", message),
            Err(OrderError::Empty) => println!("Nothing to order"),
            Err(OrderError::TooMany(n)) => println!("{} is too many", n),
        }
    }
}
