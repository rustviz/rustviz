#![allow(unused)]

fn found(scores: Vec<i32>) -> bool {
    scores.contains(&1)
}

fn another_score(scores: Vec<i32>, score: i32) -> bool {
    scores.contains(&score)
}

fn either_score(scores: &[i32]) -> bool {
    scores.contains(&2) || scores.contains(&(10 - 3 * 2))
}

fn a_letter(letters: Vec<char>) -> bool {
    letters.contains(&'a')
}

fn below_zero(numbers: Vec<i32>) -> bool {
    numbers.contains(&-1)
}

fn any_mark(marks: &[bool]) -> bool {
    marks.contains(&!false)
}

fn written_in_the_margin() {
    let score = &3;
    println!("{score}");
}

fn points(n: &i32) -> i32 {
    *n
}

fn bonus(full: bool) -> i32 {
    points(if full { &5 } else { &2 })
}

fn points_to_show(entered: bool, score: i32) -> i32 {
    let answer = if entered {
        &score
    } else {
        &0
    };
    *answer
}

fn print_both(scores: Vec<i32>) {
    println!("{} {}", scores.contains(&1), scores.contains(&2));
}

fn marked() {
    let mark = Some(&4);
}

fn by_copy() -> i32 {
    let first = &3;
    let next = first;
    *next
}

fn play(ready: bool) -> bool {
    let start = if ready { &true } else { &false };
    *start
}

fn bonus_to_read(full: bool) -> &'static i32 {
    if full { &5 } else { &2 }
}

fn store_them() {
    let scores = vec![&2, &5];
    println!("{}", scores[0]);
}
