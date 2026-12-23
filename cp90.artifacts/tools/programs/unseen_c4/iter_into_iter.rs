#[derive(Debug)]
struct User {
    name: String,
    active: bool,
}

fn active_names(users: Vec<User>) -> Vec<String> {
    users
        .into_iter()
        .filter(|user| user.active)
        .map(|user| user.name)
        .collect()
}

fn main() {
    let users = vec![
        User { name: String::from("sam"), active: true },
        User { name: String::from("kat"), active: false },
        User { name: String::from("lou"), active: true },
    ];
    println!("{:?}", users[0]);
    let names = active_names(users);
    println!("Active: {:?}", names);
}
