fn capitalize(name: &mut String) {
    if let Some(first) = name.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    name.push('.');
}

fn main() {
    let mut names = vec![String::from("ann"), String::from("bob")];
    for name in names.iter_mut() {
        capitalize(name);
    }
    let joined = names.join(" ");
    println!("{joined}");
}
