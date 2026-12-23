struct Account {
    owner: String,
    balance: i64,
}

impl Account {
    fn owner(&self) -> &str {
        &self.owner
    }

    fn balance_mut(&mut self) -> &mut i64 {
        &mut self.balance
    }
}

fn main() {
    let mut account = Account { owner: String::from("Greta"), balance: 100 };

    let balance = account.balance_mut();
    *balance += 50;
    *balance -= 30;

    let owner = account.owner();
    println!("{} has {} dollars", owner, account.balance);
}
