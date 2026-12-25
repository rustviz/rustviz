// There is no place for an extra statement between these operands.
fn together(mut n: i32) {
    let pair = (
        &mut n,
        7,
    );
    *pair.0 += pair.1;
}

struct Pair {
    first: String,
    other: String,
}

fn send(_: String) {}

fn separately(p: Pair) {
    let _result = (
        send(p.first),
        p.other.len(),
    );
}

fn argument(mut v: Vec<usize>) {
    v.push(
        v.len(),
    );
}

fn main() {}
