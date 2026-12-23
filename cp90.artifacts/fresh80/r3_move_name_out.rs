struct Employee {
    name: String,
    email: String,
    age: u32,
}

fn main() {
    let employee = Employee {
        name: String::from("Priya"),
        email: String::from("priya@example.com"),
        age: 29,
    };

    let name = employee.name;
    println!("Hello, {}", name);

    println!("Write to {}", employee.email);
    println!("Age: {}", employee.age);
}
