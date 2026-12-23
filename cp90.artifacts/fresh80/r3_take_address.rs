struct Address {
    street: String,
    city: String,
}

struct Customer {
    name: String,
    address: Address,
}

fn print_label(address: &Address) {
    println!("{}, {}", address.street, address.city);
}

fn main() {
    let customer = Customer {
        name: String::from("Omar"),
        address: Address {
            street: String::from("12 Mill Lane"),
            city: String::from("York"),
        },
    };

    print_label(&customer.address);
    let address = customer.address;
    let city = address.city;
    println!("{} lives in {}", customer.name, city);
    println!("Street: {}", address.street);
}
