#![allow(unused)]

struct Person {
    name: String,
    age: u32,
}

fn show(user: Person) {
    let n = user.name;
    println!("{} {}", n, user.age);
}

struct User {
    name: String,
    age: u32,
    email: String,
    id: usize,
}

fn more(user: User) {
    let n = user.name;
    println!("{}", user.age);
}

fn text(s: &String) {}
fn receives(n: String, k: u32) {}

fn both(user: User) {
    text(&user.name);
    let n = user.age;
    receives(user.name, user.age);
}

fn number(mut user: User) -> u32 {
    let x = user.age;
    let n = user.name;
    let y = user.age;
    x + y
}

fn address(mut user: User) -> String {
    let r = &user.age;
    let text = user.name;
    let y = *r;
    text
}

fn lost(mut user: User) {
    let r = &mut user;
    let x = user.age;
    let n = 0;
}

fn replace_without_drop(mut user: Person, other: Person) {
    let r = &user.age;
    let n = user.name;
    user = other;
    let k = 0;
}

fn replace_with_drop(mut user: User, other: User) {
    let r = &user.age;
    let n = user.name;
    user = other;
    let k = 0;
}
