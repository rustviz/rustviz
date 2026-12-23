struct User {
    name: String,
}

fn rename(user: &mut User, options: &[&str]) {
    let name = &mut user.name;
    for option in options {
        if option.is_empty() {
            break;
        }
        name.push_str(option);
    }
    user.name.push('.');
}

fn main() {
    let mut user = User { name: String::from("x") };
    rename(&mut user, &["Al", ""]);
}
