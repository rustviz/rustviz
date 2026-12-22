struct Account {
    owner: String,
    cents: i64,
}
struct Bank {
    accounts: Vec<Account>,
    fees: i64,
}
impl Bank {
    fn withdraw(&mut self, i: usize, cents: i64) -> Result<i64, String> {
        let account = self.accounts.get_mut(i).ok_or("no such account")?;
        if account.cents < cents {
            return Err(format!("{} is short", account.owner));
        }
        account.cents -= cents;
        self.fees += 1;
        Ok(account.cents)
    }
}
fn main() {
    let ana = Account { owner: String::from("Ana"), cents: 500 };
    let mut bank = Bank { accounts: vec![ana], fees: 0 };
    match bank.withdraw(0, 200) {
        Ok(left) => println!("{left} left"),
        Err(why) => println!("{why}"),
    }
    println!("{}", bank.fees);
}
