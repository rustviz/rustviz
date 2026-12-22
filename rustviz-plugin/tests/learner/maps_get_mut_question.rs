use std::collections::HashMap;

fn withdraw(bank: &mut HashMap<String, i64>, who: &str, amount: i64) -> Result<i64, String> {
    let balance = bank.get_mut(who).ok_or(String::from("no account"))?;
    if *balance < amount {
        return Err(format!("only {balance} left"));
    }
    *balance -= amount;
    Ok(*balance)
}

fn main() {
    let mut bank = HashMap::new();
    bank.insert(String::from("ann"), 50);
    match withdraw(&mut bank, "ann", 20) {
        Ok(rest) => println!("{rest}"),
        Err(why) => println!("{why}"),
    }
    println!("{}", bank.len());
}
