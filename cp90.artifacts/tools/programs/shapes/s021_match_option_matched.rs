fn find_age(name: &str) -> Option<u32> {
    if name == "Ana" { Some(31) } else { None }
}

fn main() {
    let age = find_age("Ana");
    match age {
        Some(years) => println!("{years} years"),
        None => println!("unknown"),
    }
    println!("{age:?}");
}
