#![allow(unused)]

fn label<'a>(left: &'a String, right: &'a String) -> &'a String {
    left
}

fn edit(mut left: String, mut right: String, change_left: bool) {
    let text = label(&left, &right);
    println!("{text}");
    if change_left {
        left.push_str("!");
    } else {
        right = String::from("new");
    }
    let final_left = left;
    let final_right = right;
}

fn counter(score: &mut i32) -> &mut i32 {
    score
}

fn bonus(mut score: i32, lucky: bool) {
    let p = counter(&mut score);
    if lucky {
        *p += 5;
        score += 1;
    }
    let total = score * 2;
    println!("{total}");
}

fn pass(mut score: i32, ready: bool) {
    let p = counter(&mut score);
    if ready {
        let q = p;
        *q = 4;
    }
    let total = score;
}
