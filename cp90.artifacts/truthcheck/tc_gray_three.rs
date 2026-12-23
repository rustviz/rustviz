enum M { Quit, Write(String), Move }
fn f(m: M) {
    match m {
        M::Quit => println!("quit"),
        M::Write(t) => drop(t),
        M::Move => println!("move"),
    }
}
fn main() {}
