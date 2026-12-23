struct Account {
    nickname: Option<String>,
}

fn show(account: &Account) {
    let nickname = account.nickname.as_ref();
    match nickname {
        Some(name) => println!("nickname: {}", name),
        None => println!("no nickname"),
    }
}

fn main() {
    let mut account = Account { nickname: None };
    show(&account);

    account.nickname = Some(String::from("sunny"));
    if let Some(name) = account.nickname.as_mut() {
        name.push_str("_99");
    }
    show(&account);

    let old = account.nickname.take().unwrap_or_default();
    println!("removed {}", old);
    show(&account);
}
