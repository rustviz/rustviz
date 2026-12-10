// fubatch3 item 2: code after a `loop` that a `break` inside an `if` (or a
// `match` arm) leaves runs once the loop ends, whichever pass that is: the
// value it returns isn't returned "on the If path" (base) or "on the None
// path".
fn collect(limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        let item = format!("item{i}");
        if i == limit {
            break;
        }
        out.push(item);
        i += 1;
    }
    out
}

fn drain(mut it: std::vec::IntoIter<String>) -> Vec<String> {
    let mut kept = Vec::new();
    loop {
        match it.next() {
            Some(x) => kept.push(x),
            None => break,
        }
    }
    kept
}

fn main() {
    let a = collect(2);
    let b = drain(vec![String::from("x")].into_iter());
    println!("{:?} {:?}", a, b);
}
