#![allow(unused)]

struct User {
    name: String,
    email: String,
}

fn replace(mut user: User, a: String, b: String) {
    user.email = a;
    let old = user.email;
    user.email = b;
    let again = user;
}

fn below(mut user: User, a: String) {
    user.email = a;
}

fn empty(mut user: User, a: String, b: String) {
    let n = user.name;
    let e = user.email;
    user.email = a;
    user.name = b;
    let whole = user;
}

fn one_left(mut user: User, a: String) {
    let n = user.name;
    let e = user.email;
    user.email = a;
}

fn one_old(mut user: User, a: String, next: User) {
    let n = user.name;
    user.email = a;
    user = next;
}

fn disjoint(mut user: User, a: String) {
    let r = &user.name;
    user.email = a;
    let s = r;
}

fn loses(mut user: User, a: String) {
    let r = &user.name;
    user.name = a;
    let k = 0;
}

fn root(mut user: User, a: String) {
    let r = &user;
    user.name = a;
    let k = 0;
}

fn self_move(mut user: User) {
    let r = &user.name;
    user.name = user.name;
    let k = 0;
}

fn from_sibling(mut user: User) {
    user.name = user.email;
    let n = user.name;
}

fn other(mut user: User, sender: User) {
    user.email = sender.email;
    let name = sender.name;
}

fn install(mut user: User, next: User, value: String) {
    user.email = deliver(value, user = next);
}

fn deliver(first: String, then: ()) -> String { first }

fn twice(mut p: User, next: User) {
    p.name = deliver(p.email, p = next);
}

fn on_one_row(mut u: User, a: String, b: String) { u.name = a; u.name = b; }

fn one_at_a_time(mut user: User) {
    let old = user.email;
    user.name = user.name;
    user.email = user.name;
}
