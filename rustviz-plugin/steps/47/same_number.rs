#![allow(unused)]

fn number() -> u8 { 7 }
fn take(x: u8) -> u8 { x }

fn copied() {
    let number = number();
    let take = take(take(number));
}

fn input(take: u8) {
    crate::take(take);
}

fn printed(println: u8) {
    println!("{println}");
}
