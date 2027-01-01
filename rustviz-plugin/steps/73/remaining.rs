#![allow(unused)]

struct User {
    name: String,
    email: String,
    visits: u32,
}

fn send(r: &mut User) {
    let whole;
    let name;
    {
        let q = r;
        whole = &*q;
        name = &q.name;
    }
    println!("{} visits for {}", whole.visits, name);
}

fn both(r: &mut User) {
    let name;
    let email;
    {
        let q = r;
        name = &mut q.name;
        email = &mut q.email;
    }
    name.push('!');
    email.push_str(".org");
}

fn together(mut user: User) {
    let name: &mut String;
    let email: &mut String;
    {
        let q = &mut user;
        name = &mut q.name;
        email = &mut q.email;
    }
    name.push('!');
    email.push_str(".org");
    let text = user.name;
}
