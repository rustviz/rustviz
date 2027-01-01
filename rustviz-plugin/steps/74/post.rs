#![allow(unused)]

struct Address {
    street: String,
    city: String,
}

struct User {
    name: String,
    address: Address,
}

fn show(s: &String) {}

fn use_user(user: User) {}

fn visit(mut user: User) {
    let street = user.address.street;
    let city = &user.address.city;
    println!("{}", user.name);
    user.address.street = street;
    show(city);
    use_user(user);
}

fn forward(mut user: User, text: String) {
    let street = &mut user.address.street;
    println!("{}", user.address.city);
    street.push_str("!");
    user.address.city = text;
}

fn finish(user: User) {
    let street = user.address.street;
    println!("{}", user.address.city);
}

impl User {
    fn rename(&mut self, name: String) {
        self.address.street = name;
        self.address.city.push('!');
    }

    fn print(&self) {
        println!("{} {}", self.address.street, self.address.city);
    }
}
