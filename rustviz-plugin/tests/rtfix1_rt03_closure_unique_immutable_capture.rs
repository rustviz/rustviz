fn main() {
    let mut text = String::from("hello");
    let r = &mut text;
    let mut add_bang = || {
        r.push_str("!");
    };
    if should_shout() {
        add_bang();
    }
    println!("{}", r);
    println!("{}", text);
}

fn should_shout() -> bool {
    true
}
