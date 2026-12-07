// nrfix2: bindings the student named `_1`..`_5` beside compiler
// temporaries of the same MIR index (the `make("b")` temporary is MIR's
// `_5`). Each is its own place: `_5` (a usize) drops nothing; the
// temporary's drop is the temporary's own.
fn make(s: &str) -> String {
    String::from(s)
}

fn main() {
    let _1 = make("a");
    let _2 = &make("b");
    let _3 = make("c").len();
    let _4 = &make("d");
    let _5 = _2.len() + _4.len() + _3;
    println!("{} {} {}", _1, _2, _5);
}
