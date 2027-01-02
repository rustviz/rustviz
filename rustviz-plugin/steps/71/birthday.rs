#![allow(unused)]

struct User {
    name: String,
    age: u32,
}

fn birthday(mut user: User) {
    let r = &user.name;
    user.age += 1;
    println!("{}", r);
}

fn later(mut user: User) {
    let r = &user.name;
    user.age = 21;
    let s = r;
    let name = user.name;
    user.age += 1;
    user.name = name;
    let t = user;
}

fn two(mut user: User) {
    let r = &user.age;
    user.age += *r;
    let n = user.age;
}

fn swap_in(mut user: User, next: User) -> u32 {
    user.age += amount(user = next, 2);
    user.age
}

fn add(mut user: User) -> u32 {
    let r = &user.age;
    user.age += user.age;
    user.age
}

fn call(mut user: User) {
    let r = &user.name;
    println!("{} {}", user.name, size({
        user.age = 42;
        user.age
    }));
    let t = r;
}

fn size(n: u32) -> u32 { n }
fn amount(before: (), n: u32) -> u32 { n }

fn through(mut user: User, r: &u32) {
    user.age = *r;
}

fn one_line(mut user: User) { let r = &user.name; user.age += 1; let s = r; }
