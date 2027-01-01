#![allow(unused)]

fn lead<'a>(home: &'a i32, away: &'a i32, tied: bool) -> &'a i32 {
    if tied || *home > *away { home } else { away }
}

fn above_zero(n: &i32) -> bool { *n > 0 }

fn equal_score(a: &i32, b: &i32) -> bool { *a == *b }

fn check_score(skip: bool, extra: bool, mut home: i32, mut away: i32) {
    let mut current = &home;
    let best = lead(current, &away, skip || {
        current = &away;
        !extra && equal_score(current, &home)
    });
    let ok = skip && above_zero(best);
    away += 1;
    home += 1;
    // above_zero(best);
}

fn second_game(played: bool, mut home: i32, mut away: i32) {
    let mut score = lead(&home, &away, false);
    if played && above_zero(score) {
        score = &away;
    } else if !played || *score == 0 {
        score = &home;
    }
    let number = *score;
    home += 1;
    away += 1;
    // above_zero(score);
}

fn read_in_order(new: bool, mut a: i32, mut b: i32, c: i32) {
    let mut page = &a;
    let updated = new && {
        page = lead(&b, &c, false);
        true
    };
    let other = lead(page, &c, !new || above_zero(page));
    let got = *other;
    a += 1;
    b += 2;
    // above_zero(other);
}
