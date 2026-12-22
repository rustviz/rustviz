// Fixed error[E0506]: cannot assign to `score` because it is borrowed
use std::cell::Cell;

fn main() {
    let score = Cell::new(0);
    let board = &score;
    for throw in [20, 5, 60] {
        if throw < 10 {
            println!("weak throw");
            continue;
        }
        score.set(score.get() + throw);
        println!("board shows {}", board.get());
    }
    println!("final {}", score.get());
}
