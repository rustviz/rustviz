// shape: fields: struct update syntax moving a String field.
// Found by ver13 (probes/shapes/s38_struct_update_move.rs).
struct User {
    name: String,
    email: String,
    age: u32,
}

fn main() {
    let u1 = User { name: String::from("a"), email: String::from("e"), age: 3 };
    let u2 = User { email: String::from("f"), ..u1 };
    println!("{} {} {}", u1.email, u2.name, u1.age);
}
