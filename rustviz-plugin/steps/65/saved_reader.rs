#![allow(unused)]

struct BoxScore {
    points: i32,
}

fn number(card: &BoxScore) -> &i32 {
    &card.points
}

fn show(card: BoxScore) {
    let p = number(&card);
    let q = p;
    let next = *q + 1;
    let saved = card;
    println!("{next}");
}
