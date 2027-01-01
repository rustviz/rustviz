#![allow(unused)]

fn view(n: &i32) -> &i32 {
    n
}

fn update(mut score: i32, show: bool) {
    let current = view(&score);
    if show {
        let saved = *current;
        println!("{saved}");
    }
    score += 1;
}
