#![allow(unused)]

fn add_one(x: i32) -> i32 { x + 1 }

fn number_of_races(long: bool) -> Vec<i32> {
    vec![5; if long { 10 } else { 4 }]
}

fn again(ready: bool, n: i32) -> Vec<i32> {
    vec![match ready { true => n, false => n }]
}

fn several_lines(ready: bool, extra: bool, n: i32) {
    let scores = vec![
        if ready {
            add_one(
                n
            )
        } else {
            n + 1
        },
        if extra {
            1
        } else {
            0
        }
    ];
    println!("{scores:?}");
}

fn score_card(ready: bool, late: bool, points: i32) {
    let cards = vec![
        if ready && !late { points } else { 0 },
        3,
        if late || !ready { points + 2 } else { points - 1 },
    ];
    println!("{cards:?}");
}

fn checked(ready: bool, late: bool, book: String) {
    let notes = vec![if ready { !late && book.is_empty() } else { late }];
    println!("{notes:?}");
}

fn three_options(first: bool, second: bool) -> usize {
    let scores = vec![if first { 1 } else if second { 2 } else { 3 }];
    scores.len()
}

fn count(scores: Vec<i32>) -> usize {
    scores.len()
}

fn request_scores(ready: bool) -> usize {
    count(vec![if ready { 1 } else { 0 }])
}

fn has_a_score(ready: bool) -> bool {
    !vec![if ready { 1 } else { 2 }].is_empty()
}

fn print_scores(ready: bool) {
    println!("{:?}", vec![if ready { 3 } else { 0 }]);
}

fn another_round(ready: bool, optional: bool) {
    let mut scores = vec![1];
    scores = vec![if ready { 2 } else { 3 }; if optional { 2 } else { 1 }];
    println!("{scores:?}");
}

fn same_score(ready: bool) -> Vec<i32> {
    vec![if ready { 2 } else { 2 }, 2]
}
