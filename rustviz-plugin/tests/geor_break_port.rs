// geoR (D35 a): a `break` from an `if` nested in a `while` body whose test
// divides the place. The `break` leaves the arm's own lane; its path is
// drawn beside the code it skips and slants into the loop test's join, where
// the loop's exits meet (after the loop t holds what the `break` path or the
// test's false edge brings).
fn kept(mut i: usize, c: bool) {
    let s = String::from("s");
    let mut t = String::new();
    while i > 0 {
        if c {
            t = s;
            break;
        }
        i -= 1;
    }
    println!("{}", t);
}

fn main() {
    kept(2, true);
}
