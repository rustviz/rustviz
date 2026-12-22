#[derive(Debug)]
struct Profile {
    name: String,
    email: String,
    age: u32,
}
fn birthday(p: Profile) -> Profile {
    let age = p.age + 1;
    Profile { age, ..p }
}
fn main() {
    let ana = Profile { name: String::from("Ana"), email: String::from("a@x"), age: 30 };
    let bo = Profile { name: String::from("Bo"), ..ana };
    println!("{} was {}", ana.name, ana.age);
    let bo = birthday(bo);
    let email = if bo.age > 30 {
        bo.email
    } else {
        String::from("hidden")
    };
    println!("{} {email}", bo.name);
}
