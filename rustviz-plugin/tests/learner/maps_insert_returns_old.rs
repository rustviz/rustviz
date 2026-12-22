use std::collections::HashMap;

fn main() {
    let mut phone = HashMap::new();
    phone.insert("Ann", String::from("555"));
    let new = String::from("777");
    let old = phone.insert("Ann", new);
    if let Some(number) = old {
        println!("replaced {number}");
    } else {
        println!("new entry");
    }
    println!("{}", phone["Ann"]);
}
