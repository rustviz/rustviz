#![allow(unused)]
fn earns_credit(ready: bool, points: Vec<i32>, book: String) -> bool {
    let title = &book;
    ready && points[0] > 1 && !title.is_empty()
}
fn earns_points(ready: bool, points: Vec<i32>) -> bool {
    ready && points[0] > 1 && points[1] > 1
}
fn reads(ready: bool, red: String, blue: String) -> bool {
    let first = &red;
    let second = &blue;
    ready && !first.is_empty() && !second.is_empty()
}
fn empty(ready: bool, red: String, blue: String) -> bool {
    let first = &red;
    let second = &blue;
    ready || first.is_empty() || second.is_empty()
}

fn new_score(ready: bool, book: String) -> i32 {
    let title = &book;
    let score = if ready && !title.is_empty() { 2 } else { 1 };
    score
}
fn last_score(ready: bool, book: String) -> i32 {
    let title = &book;
    let score;
    if ready && !title.is_empty() { score = 2; } else { score = 1; }
    score
}
