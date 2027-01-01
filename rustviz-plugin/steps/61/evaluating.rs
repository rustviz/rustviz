#![allow(unused)]

struct Card {
    name: String,
    age: usize,
    email: String,
}

fn size(n: usize) -> usize { n }
fn count(name: String) -> usize { name.len() }

fn waiting(mut p: Card) {
    println!("{} {}", p.age, size({
        let n = p.name;
        p.age
    }));
}

fn pair(mut p: Card) {
    println!("{0} {1} {2}", p.email, p.age, count(p.name));
}

fn repeated(mut p: Card) -> String {
    format!("{0} {1} {2} {0}", p.age, size(p.age), p.age)
}

fn preserve(mut p: Card) {
    let r = &p.name;
    println!("{} {} {}", p.name, size({
        let s = &p.age;
        *s
    }), p.age);
    let t = r;
}

fn shadow(mut p: Card) {
    println!("{} {}", p.name, size({
        let p = 3;
        p
    }));
}

fn lines(mut p: Card) {
    println!(
        "{} {}",
        p
            .name,
        size({
            let n = p.email;
            p.age
        }),
    );
}

#[repr(packed)]
struct Byte { n: u8 }

fn byte(p: Byte) {
    println!("{}", p.n);
}

fn packed(p: Byte) {
    println!("{} {}", p.n, size(2));
}

const NUMBER: Byte = Byte { n: 1 };
fn constant() -> u8 {
    NUMBER.n
}

fn same(mut x: usize) -> String {
    format!("{0} {1} {2} {0}", x, size(x), x)
}

fn add(a: &usize, n: usize, b: &usize) {}

fn separate(mut p: Card) {
    add(&p.age, size(p.age), &p.age);
}

fn plain(mut x: usize) {
    add(&x, size(x), &x);
}

fn pointer(mut p: Card) {
    let r = &p.name;
    let n = p.email;
    println!("{}", r);
    let s = p.name;
}

fn both_paths(mut p: Card) {
    let r = &p.name;
    let s = r;
    println!("{} {} {}", p.name, s, p.age);
    let n = p.name;
}

fn through_copy(mut p: Card) {
    let r = &p.name;
    let s = r;
    println!("{} {} {}", s, size({
        let n = p.email;
        p.age
    }), r);
    let x = p.name;
}
