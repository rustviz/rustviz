// The reference groups both the callable and its lifetime bound.
// "limit is an immutable reference" and "test gets a value" describe
// different bindings. The type of the borrowed result keeps the bound.
fn threshold(limit: &u32) -> impl Fn(&u32) -> bool + '_ {
    move |n| n >= limit
}

fn main() {
    let minimum = 4;
    let test = threshold(&minimum);
    let borrowed = &test;
    let _ = borrowed(&5);
}
