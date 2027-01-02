#![allow(unused)]

struct Pair {
    first: i32,
    second: i32,
}

fn first<'a>(pair: &'a mut Pair) -> &'a mut i32 {
    &mut pair.first
}

fn change(mut pair: Pair) {
    let left = first(&mut pair);
    *left = 5;
    let after = pair;
}
