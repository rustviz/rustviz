struct Account {
    owner: String,
    balance: i64,
}
impl Account {
    fn deposit(&mut self, amount: i64) {
        self.balance += amount;
    }
    fn summary(&self) -> String {
        format!("{}: {}", self.owner, self.balance)
    }
}
fn main() {
    let mut acct = Account { owner: String::from("Ana"), balance: 10 };
    acct.deposit(5);
    let line = acct.summary();
    println!("{line}");
    if acct.balance > 10 {
        acct.deposit(1);
    }
    println!("{}", acct.owner);
}
