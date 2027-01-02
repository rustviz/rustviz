#![allow(unused)]

struct Scores {
    left: u32,
    right: u32,
}

struct Match {
    scores: Scores,
    played: u32,
}

fn update(r: &mut Scores, other: &Scores) {
    r.right = other.left;
    r.left += (*r).right;
}

fn copy(r: &mut Scores) {
    let old = &r.left;
    r.left = *old;
    r.right = r.left;
}

fn reset(game: &mut Match, from: &Scores) {
    game.scores = Scores {
        left: from.right,
        right: from.left,
    };
    game.played = 0;
}

fn change(mut game: Match) {
    let s = &mut game.scores;
    let a = &mut s.left;
    let b = &mut s.right;
    *a = *b;
    *b += 1;
    let n = s.left;
    game.played += 1;
}

fn count_pair(r: &mut Scores) {
    let x = &mut r.left;
    let y = &mut r.right;
    r.left += 1;
    let n = r.right;
}

fn build(r: &Scores) -> (u32, u32) {
    (r.left, r.right)
}
