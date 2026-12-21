// fubatch1 item 6: a value moved into a closure that is passed to a call
// is dropped with the closure, unless the closure's body takes it out.
// v: the body only lends it to push (`&mut`), so it drops with the
// closure. s: only read. t: `mem::take` swaps an empty String in and
// returns the original, which run hands to out: not dropped with the
// closure.
fn apply<F: FnOnce()>(f: F) { f() }
fn run<F: FnMut() -> String>(mut f: F) -> String { f() }

fn main() {
    let mut v = vec![String::from("x")];
    apply(move || v.push(String::from("y")));
    let s = String::from("a");
    apply(move || { s.len(); });
    let mut t = String::from("t");
    let out = run(move || std::mem::take(&mut t));
    println!("{out}");
}
