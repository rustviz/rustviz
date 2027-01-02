#![allow(unused)]

fn point(score: &mut i32) {
    *score += 1;
}

fn play(red: bool, mut home: i32, mut away: i32) {
    point(if red {
        &mut home
    } else {
        &mut away
    });
    println!("{home} {away}");
}
