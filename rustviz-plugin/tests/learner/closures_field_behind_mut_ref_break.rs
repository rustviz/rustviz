struct User {
    name: String,
}

fn rename(user: &mut User, options: &[&str]) {
    let mut set_name = |name: &str| user.name = name.to_string();
    for option in options {
        if option.is_empty() {
            break;
        }
        set_name(option);
    }
    user.name.push('.');
}

fn main() {
    let mut user = User { name: String::from("x") };
    rename(&mut user, &["Al", ""]);
    println!("{}", user.name);
}
