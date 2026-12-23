//! A macro of the program's own makes a closure and an `async` block that use
//! the reader's variables: what they take is drawn, what they do with it isn't.
macro_rules! later {
    ($e:expr) => {
        move || $e
    };
}

macro_rules! hand_over {
    ($e:expr) => {
        drop(async move { $e.len() })
    };
}

fn main() {
    let s = String::from("a");
    let t = String::from("b");
    let f = later!(s.len());
    let n = f();
    hand_over!(t);
    println!("{n}");
}
