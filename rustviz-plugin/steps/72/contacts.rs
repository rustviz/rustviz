#![allow(unused)]

struct User {
    name: String,
    email: String,
}

fn send(mut user: User) {
    let e = &mut user.email;
    println!("{}", user.name);
    e.push('!');
    println!("{}", user.email);
}

fn rename(name: &mut String) {
    *name = String::from("Linh");
}

fn edit(mut user: User) {
    rename(&mut user.name);
    user.email.push_str(".org");
}

fn together(mut user: User) {
    let e = &mut user.email;
    let n = user.name;
    e.push_str(".org");
}

fn replace(mut user: User, text: String) {
    let e = &mut user.email;
    let next = &mut *e;
    *next = text;
    let first = user.name;
    let second = user.email;
}
