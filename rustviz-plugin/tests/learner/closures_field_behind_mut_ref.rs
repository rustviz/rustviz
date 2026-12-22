struct User {
    name: String,
    changes: u32,
}

fn rename(user: &mut User, options: &[&str]) {
    let mut set_name = |name: &str| user.name = name.to_string();
    for option in options {
        if option.is_empty() {
            break;
        }
        set_name(option);
        user.changes += 1;
    }
    user.name.push('.');
}

fn main() {
    let mut user = User { name: String::from("x"), changes: 0 };
    rename(&mut user, &["Al", "Alma", "", "Zoe"]);
    println!("{} after {} changes", user.name, user.changes);
}
