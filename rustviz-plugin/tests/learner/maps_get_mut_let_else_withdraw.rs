use std::collections::HashMap;

fn withdraw(accounts: &mut HashMap<String, u32>, name: &str, amount: u32) -> Option<u32> {
    let Some(balance) = accounts.get_mut(name) else {
        println!("no account for {name}");
        return None;
    };
    if *balance < amount {
        return None;
    }
    *balance -= amount;
    Some(*balance)
}

fn main() {
    let mut accounts = HashMap::new();
    accounts.insert(String::from("ana"), 50);
    let left = withdraw(&mut accounts, "ana", 20);
    println!("{left:?}");
    println!("{:?}", withdraw(&mut accounts, "bob", 5));
}
