fn put_stamp(text: &mut String, paid: bool, local: bool) {
    if text.is_empty() || !paid {
        text.push_str("Return to sender");
    } else if paid && local {
        text.push_str(" / town post");
    } else {
        text.push_str(" / airmail");
    }
}

fn main() {
    let mut address = String::from("Apple Street");
    put_stamp(&mut address, true, false);
    println!("{address}");
}
