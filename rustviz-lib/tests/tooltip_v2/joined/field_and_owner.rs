struct User {
    name: String,
    age: u8,
}
fn main() {
    let mut u = User { name: String::from("al"), age: 3 };
    let long = u.name.len() > 1;
    let r = if long { Some(u.name.as_mut_str()) } else { None };
    println!("{}", u.age);
    if let Some(n) = r {
        n.make_ascii_uppercase();
    }
    println!("{}", u.name);
}
