struct Account {
    owner: String,
    balance: i64,
}

impl Account {
    fn deposit(&mut self, amount: i64) {
        self.balance += amount;
    }

    fn withdraw(&mut self, amount: i64) -> Result<i64, String> {
        if amount > self.balance {
            return Err(format!("{} has only {}", self.owner, self.balance));
        }
        self.balance -= amount;
        Ok(self.balance)
    }
}

fn main() {
    let mut account = Account { owner: String::from("Nina"), balance: 100 };
    account.deposit(50);
    match account.withdraw(500) {
        Ok(rest) => println!("New balance: {}", rest),
        Err(e) => println!("Failed: {}", e),
    }
    let result = account.withdraw(30);
    println!("{:?}", result);
}
