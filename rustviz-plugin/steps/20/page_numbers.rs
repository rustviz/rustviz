#![allow(unused)]

fn next_page(n: i32) {
    println!("Next page {}", n + 1);
}

fn total(a: i32, b: i32) {
    println!("{} {}", a + b, a - b);
}

fn pages(a: i32, b: i32) {
    println!("{0} {0}", (
        a +
        b
    ));
}

fn score(x: i32, d: i32) {
    println!("{} {} {}", x / d, -x, x % d);
}

fn labels(n: usize) {
    let labels = vec![
        format!("{}", n + 1),
        format!("{:>w$}", n, w = n + 1),
    ];
}

fn titles(mut v: Vec<i32>) {
    println!("{} {}", v.len() - 1, v.pop().unwrap());
}

fn next_count(n: &i32, m: i32) {
    println!("{}", *n + m);
}

fn same_title(a: String, b: String) {
    println!("{}", a == b);
    let names = vec![a, b];
}
