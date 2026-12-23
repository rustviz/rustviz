#[derive(Debug)]
enum BankError {
    NotEnough(u32),
    Locked,
}

struct Account {
    balance: u32,
    locked: bool,
}

impl Account {
    fn withdraw(&mut self, amount: u32) -> Result<u32, BankError> {
        if self.locked {
            return Err(BankError::Locked);
        }
        if amount > self.balance {
            return Err(BankError::NotEnough(amount - self.balance));
        }
        self.balance -= amount;
        Ok(self.balance)
    }
}

fn main() -> Result<(), BankError> {
    let mut account = Account { balance: 80, locked: false };
    let left = account.withdraw(30)?;
    println!("{} left", left);
    account.withdraw(100)?;
    println!("Second withdrawal worked");
    Ok(())
}
