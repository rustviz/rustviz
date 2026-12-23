#[derive(Debug)]
enum BankError {
    UnknownAccount(String),
    NotEnoughMoney { needed: u32, available: u32 },
}

struct Bank {
    accounts: Vec<(String, u32)>,
}

impl Bank {
    fn find(&mut self, name: &str) -> Result<&mut (String, u32), BankError> {
        for account in self.accounts.iter_mut() {
            if account.0 == name {
                return Ok(account);
            }
        }
        Err(BankError::UnknownAccount(name.to_string()))
    }

    fn pay(&mut self, name: &str, amount: u32) -> Result<(), BankError> {
        let account = self.find(name)?;
        if account.1 < amount {
            return Err(BankError::NotEnoughMoney { needed: amount, available: account.1 });
        }
        account.1 -= amount;
        Ok(())
    }
}

fn main() {
    let mut bank = Bank { accounts: vec![("Tom".to_string(), 80)] };
    println!("{:?}", bank.pay("Tom", 50));
    println!("{:?}", bank.pay("Tom", 50));
}
