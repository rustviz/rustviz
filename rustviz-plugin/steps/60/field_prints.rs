#![allow(unused)]

struct User {
    name: String,
    age: u32,
}

fn show(user: User) {
    println!("{} is {}", user.name, user.age);
    println!("{}", user.name);
}

struct Point {
    x: i32,
    y: i32,
}

fn point(p: Point) {
    println!("{} {}", p.x, p.y);
}

fn survives(user: User) {
    let r = &user;
    println!("{}", user.name);
    let q = r;
}

fn replaces(mut user: User, next: User) -> User {
    print!("{}", user.name);
    user = next;
    user
}

fn expires(mut user: User) {
    let r = &mut user;
    println!(
        "{}",
        user
            .name
    );
    let n = 1;
}
