#![allow(unused)]

fn next(n: i32) -> i32 {
    n + 1
}

fn a_copy(mut x: i32) {
    println!("{} {}", { x }, {
        x = 0;
        x
    });
}

fn a_sum(mut x: i32) {
    println!("{} {}", x + 1, {
        x += 1;
        x
    });
}

fn a_call(mut x: i32) {
    println!("{} {}", next(x), {
        x = 2;
        x
    });
}

fn read(x: i32, y: i32) {
    println!("{}", {
        let total = x + y;
        total
    });
}

fn the_longer_title(mut title: String) {
    println!("{} {}", title.len() + 1, {
        title.clear();
        title.len()
    });
}

fn before_clearing(mut scores: Vec<i32>) {
    println!("{} {}", { scores[0] }, {
        scores.clear();
        scores.len()
    });
}

fn through_a_reference(x: &i32) {
    println!("{}", { *x });
}

fn a_local(title: String) {
    println!("{}", {
        let first = title;
        first.len()
    });
}

fn a_score(ready: bool, x: i32, y: i32) {
    println!("{}", if ready { x } else { y });
}

fn part_of_a_sum(ready: bool, x: i32) {
    println!("{}", if ready { x + 1 } else { 0 });
}

fn several_calls(a: i32, b: i32) {
    println!("{}", match a > b {
        true => next(a),
        false => next(b),
    });
}

fn choose_a_number(ready: bool, x: i32, y: i32) {
    println!("{}", {
        let total = x + y;
        if ready && total > 0 {
            total
        } else {
            y
        }
    });
}

fn the_long_name(short: String, long: String, ready: bool) {
    println!("{}", if ready {
        let title = long;
        title.len()
    } else {
        short.len()
    });
}

fn two_answers(ready: bool, x: i32, y: i32) {
    println!("{} {}",
        if ready { next(x) } else { next(y) },
        if x > y { x } else { y }
    );
}

fn checking_the_number(ready: bool, x: i32, y: i32) {
    assert_eq!(
        if ready { x } else { y },
        if ready { x } else { y }
    );
}

fn bounded(value: i32, low: i32, high: i32) {
    println!("{}", {
        let above = value > low;
        above && value < high
    });
}

fn an_alternative(ready: bool, x: i32, y: i32) {
    println!("{}", if ready {
        x > 0 && y > 0
    } else {
        x > 0 || y > 0
    });
}

fn use_a_name(text: String) -> bool {
    text.is_empty()
}

fn test(ready: bool, text: String) {
    println!("{}", {
        let title = text;
        ready || use_a_name(title)
    });
}

fn main() {
    a_copy(5);
    a_sum(5);
    choose_a_number(true, 8, 9);
}
