#![allow(unused)]

struct Ticket(u32);

fn first() {
    let bag: Vec<Ticket> = vec![];
    let saved = bag;
}

fn call() {
    let bag: Vec<Ticket> = Vec::new();
    let saved = bag;
}

fn refill(mut bag: Vec<String>) {
    let old = &bag;
    bag = vec![];
    let fresh = &bag;
}

fn moved(mut bag: Vec<String>) -> Vec<String> {
    let saved = bag;
    bag = vec![];
    saved
}

fn two() -> (Vec<()>, Vec<()>) {
    (vec![], vec![])
}

fn parcel() -> Option<Box<Vec<Ticket>>> {
    Some(Box::new(vec![]))
}
