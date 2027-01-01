#![allow(unused)]

fn page(number: Option<usize>) {
    if let Some(n) = number && n == 1 {}
}

fn twice(number: Option<usize>) {
    if let Some(index) = number && index > 0 {}
    if let Some(index) = number && index > 3 {}
}

fn grouped(first: bool, last: bool) {
    if let true = (first || last) {}
}
