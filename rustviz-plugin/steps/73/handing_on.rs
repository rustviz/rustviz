#![allow(unused)]

struct Item {
    number: u32,
    text: String,
}

struct Cart {
    item: Item,
    count: usize,
}

fn passed(r: &mut Item) {
    let q = r;
    let n = &mut q.number;
    *n += 1;
    q.number += 1;
}

fn later(r: &mut Cart) {
    let x = {
        let q = r;
        &mut q.item
    };
    x.number += 1;
    let y = &mut x.number;
    *y += 1;
}

fn named(mut cart: Cart) {
    let x = {
        let q = &mut cart;
        &mut q.item
    };
    x.number += 1;
    let y = &mut x.number;
    *y += 1;
    let n = cart.count;
}

fn original(input: &mut Cart) {
    let x = &mut input.item;
    let y = x;
    let n = &y.number;
    let t = *n;
    let r = input;
    r.count += 1;
}
