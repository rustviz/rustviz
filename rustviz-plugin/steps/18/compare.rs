#![allow(unused)]

fn compare(limit: &i32, n: i32) {
    println!("{limit} {n}");
}

fn raise(score: &mut i32) {
    *score += 10;
    compare(score, *score);
}

fn written(score: &mut i32) {
    compare(&*score, *score);
}

fn last(score: &mut i32) {
    let q = &*score;
    compare(score, *q);
}

fn later(score: &mut i32) {
    let q = &*score;
    compare(score, *q);
    let n = *q;
}

fn separate(score: &mut i32) {
    compare(score,
        *score);
}

fn next(score: &mut i32) {
    compare(score, *score + 1);
}
