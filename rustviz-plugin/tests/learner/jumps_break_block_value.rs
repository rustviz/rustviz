fn main() {
    let name = String::from("Zoe");
    let nick = String::new();
    let shown = 'pick: {
        if !nick.is_empty() {
            break 'pick nick;
        }
        if name.len() > 8 {
            break 'pick String::from("friend");
        }
        name
    };
    println!("hi {shown}");
}
