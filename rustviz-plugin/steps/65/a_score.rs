#![allow(unused)]

fn score<'a>(home: &'a i32, away: &'a i32, ours: bool) -> &'a i32 {
    if ours {
        home
    } else {
        away
    }
}

fn play(mut a: i32, mut b: i32, ours: bool) {
    let m = score(&a, &b, ours);
    let n = *m;
    a += 1;
    b += 1;
    println!("{n}");
}
