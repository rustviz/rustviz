// combo: partial_move + shadowing + reinit_field: shadowing a partially moved struct with a new struct of the same name still leaves the outer struct partially moved
struct Pair {
    a: String,
    b: String,
}

fn main() {
    let p = Pair { a: String::from("a1"), b: String::from("b1") };
    let moved = p.a;
    {
        let mut p = Pair { a: String::from("a2"), b: String::from("b2") };
        let t = p.a;
        p.a = t;
        let _whole: Pair = p;
    }
    let _ = (moved.len(), p.b.len());
}
