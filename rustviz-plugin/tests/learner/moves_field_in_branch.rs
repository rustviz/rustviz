struct Person {
    name: String,
    email: String,
    age: u32,
}
fn send(address: String) {
    println!("mail to {address}");
}
fn main() {
    let person = Person {
        name: String::from("Lee"),
        email: String::from("lee@x.org"),
        age: 41,
    };
    if person.age > 18 {
        send(person.email);
    } else {
        println!("too young: {}", person.email);
    }
    println!("{} is {}", person.name, person.age);
}
