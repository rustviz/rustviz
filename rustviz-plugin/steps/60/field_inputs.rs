#![allow(unused)]

struct Card {
    r#type: String,
    café: String,
    width: usize,
}

fn record(p: Card, note: String) -> String {
    eprintln!("{note} {1} {0} {1:?}", p.café, p.r#type);
    format!("{value:pad$}", value = p.r#type, pad = p.width)
}

fn twice(p: Card) {
    eprint!("{0} {1} {0}", p.café, p.café);
}

fn after(counts: Vec<i32>, p: Card) {
    println!("{} {}", counts.len(), p /* whose */ . café);
}

fn which(p: Card, q: Card) {
    print!("{}", p.café);
    let p = q;
    print!("{}", p.café);
}

fn waiting(mut out: Vec<String>, p: Card) {
    out.push(format!("{}", p.café));
}

struct Counter {
    n: usize,
}

impl Counter {
    fn show(&mut self, s: String) {}
}

fn same(mut c: Counter) {
    c.show(format!("{}", c.n));
}
