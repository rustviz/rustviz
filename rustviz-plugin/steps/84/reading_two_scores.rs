#![allow(unused)]

fn first_length(text: &str, ready: bool) {
    let scores = vec![if ready { text.len() } else { 0 }];
    println!("{} {}", scores[0], scores[0] + 1);
}

fn number_twice(scores: Vec<i32>) {
    println!("{} {}", scores[0], scores[0] + 1);
}

fn two_subscripts(scores: Vec<i32>) {
    println!("{} {}", scores[0], scores[1]);
}

fn two_lists(flag: bool, a: i32, b: i32) {
    let first = vec![if flag { a } else { b }]; let second = vec![if flag { b } else { a }];
    println!("{} {}", first[0], second[0]);
}

fn held_in_a_block(scores: Vec<i32>) {
    {
        let scores = vec![7];
        println!("{}", scores[0]);
    }
    println!("{}", scores[0]);
}

fn reading_before_a_change() {
    let scores = vec![5];
    let scores = { println!("{}", scores[0]); vec![6] };
    println!("{}", scores[0]);
}

fn two_visits(scores: Vec<i32>, a: bool, b: bool) {
    if a && b { println!("{}", scores[0]); }
    if a || b { println!("{}", scores[0]); }
}

fn two_lines(scores: Vec<i32>) {
    std::println
    !
    ("{}", scores[
        0
    ]);
}

fn range_and_element(scores: Vec<i32>) {
    println!("{:?} {}", &scores[
        0..1
    ], scores[0]);
}

fn add_to_a_score(scores: Vec<i32>, n: i32) {
    println!("{}", scores[0] + scores[0] + n);
}

fn next_score(scores: Vec<i32>, positions: Vec<usize>) {
    println!("{}", scores[positions[0]]);
}

fn raw_name(r#scores: Vec<i32>) {
    println!("{}", scores[0]);
}
