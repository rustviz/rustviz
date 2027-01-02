#![allow(unused, unused_parens)]

fn sum() {
    println!("{}", 2 + 3);
}

fn same_number_twice() {
    println!("{} {}", 2 + 3, 2 + 3);
}

fn three_terms() {
    println!("{}", 1 + 2 + 3);
}

fn parentheses() {
    println!("{}", (2 + 3) * (4 + 5));
}

fn more_than_two() {
    println!("{}", 2 + 3 > 2);
}

fn divided_by_two() {
    println!("{}", 8 / 2);
}

fn negative() {
    println!("{}", -3);
}

fn less_than_zero() {
    println!("{}", -(2 + 3));
}

fn decimal() {
    println!("{}", 1.1 + 2.2);
}

fn a_letter() {
    println!("{}", 'a');
}

fn one_literal() {
    println!("{}", (
        true
    ));
}

fn two_values() {
    println!("{} {}", true && false, 2 > 3);
}

fn with_a_number(n: i32) {
    println!("{} {} {}", 1 + 2, n + 3, 1 + 2);
}

fn another_call(n: i32) {
    println!("{} {}", 1 + 2, n.abs());
}

fn two_on_an_arm(ready: bool) {
    if ready {
        println!("{}", 1 + 2);
    } else {
        println!("{}", 2 + 3);
    }
}

fn one_name(name: String) {
    println!("{} {} {}", 1 + 2,
        name,
        1 + 2);
    println!("{name}");
}

fn on_two_lines() {
    println!("{}", (3 +
        4)
        * (8 - 2)
    );
}

fn as_text() -> String {
    format!("{} {}", 40 + 2, true)
}

fn remainder() {
    println!("{} {}", 10 % 3, 3 > 1 && 10 / 2 == 5);
}

fn one_decision(ready: bool) {
    println!("{} {} {}", true, ready || true, false);
}
