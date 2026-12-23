struct Account {
    owner: String,
    balance: i64,
}

impl Account {
    fn deposit(&mut self, amount: i64) {
        self.balance += amount;
    }

    fn summary(&self) -> String {
        format!("{} has {}", self.owner, self.balance)
    }
}

fn main() {
    let mut account = Account {
        owner: String::from("Nadia"),
        balance: 100,
    };

    account.deposit(50);
    let before = account.summary();
    account.deposit(25);

    println!("{}", before);
    println!("{}", account.summary());
}
