// Fixed error[E0499]: cannot borrow `*accounts` as mutable more than once at a time
struct Account {
    owner: String,
    balance: u32,
}

fn transfer(accounts: &mut Vec<Account>, from: usize, to: usize, amount: u32) -> bool {
    if accounts[from].balance < amount {
        println!("{} is short of money", accounts[from].owner);
        return false;
    }
    accounts[from].balance -= amount;
    accounts[to].balance += amount;
    true
}

fn main() {
    let mut accounts = vec![
        Account { owner: String::from("Ana"), balance: 30 },
        Account { owner: String::from("Bo"), balance: 5 },
    ];
    let done = transfer(&mut accounts, 0, 1, 20);
    println!("{done} {}", accounts[1].balance);
}
