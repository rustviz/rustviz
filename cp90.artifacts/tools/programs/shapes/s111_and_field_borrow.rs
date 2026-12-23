struct Account {
    owner: String,
    balance: i32,
}

fn close(account: &mut Account) {
    let owner = &account.owner;
    if account.balance == 0 && !owner.is_empty() {
        println!("closing the account of {owner}");
    }
    account.owner.clear();
    account.balance = -1;
}
