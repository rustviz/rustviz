#![allow(unused)]

fn add(a: i32, b: i32) -> i32 {
    a + b
}

fn square(n: i32) -> i32 {
    n * n
}

fn sum(a: i32, b: i32) {
    println!("{}", a + b);
}

fn two_numbers(a: i32, b: i32) {
    println!("{a} + {b} = {}", a + b);
}

fn one_more(a: i32, b: i32) {
    println!("{}", add(a, b) + 1);
}

fn two_squares(a: i32, b: i32) {
    println!("{}", square(a) + square(b));
}

fn two_inputs(a: i32, b: i32) {
    println!("{}", add(a + 1, b + 1));
}

fn total_length(first: String, last: String) {
    println!("{}", first.len() + last.len());
}

fn add_the_values(a: &i32, b: &i32) {
    println!("{}", *a + *b);
}

fn first_two(scores: Vec<i32>) {
    println!("{}", scores[0] + scores[1]);
}

fn sum_over_lines(a: i32, b: i32) {
    println!("{} {}",
        add(a, b),
        a +
        b);
}

fn join_names(first: String, last: String) {
    println!("{}", first + &last);
}

fn compare(a: i32, b: i32) {
    println!("{}", a + b > 10 && square(a) != b);
}
