struct Account {
    owner: String,
    balance: u32,
}

struct Bank {
    accounts: Vec<Account>,
}

impl Bank {
    fn transfer(&mut self, from: usize, to: usize, amount: u32) -> bool {
        let sender = &mut self.accounts[from];
        if sender.balance < amount {
            println!("{} is short of money", sender.owner);
            return false;
        }
        sender.balance -= amount;
        let receiver = &mut self.accounts[to];
        receiver.balance += amount;
        true
    }
}

fn main() {
    let ann = Account { owner: String::from("Ann"), balance: 50 };
    let bob = Account { owner: String::from("Bob"), balance: 0 };
    let mut bank = Bank { accounts: vec![ann, bob] };
    let done = bank.transfer(0, 1, 30);
    println!("{done} {}", bank.accounts[1].balance);
}
