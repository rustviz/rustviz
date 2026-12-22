fn main() {
    let email: Option<String> = None;
    let phone = Some(String::from("555"));
    let mut contacts = Vec::new();
    if let Some(address) = email {
        contacts.push(address);
    } else if let Some(number) = phone {
        println!("no email, using {number}");
        contacts.push(number);
    } else {
        println!("unreachable person");
    }
    println!("{contacts:?}");
}
