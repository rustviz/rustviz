// combo: partial_move + nested_box + reinit_field: moving bb.a out of Box<Box<Pair>> and re-initializing bb.a restores full ownership of the doubly-boxed Pair
struct Pair {
    a: String,
    b: String,
}

fn swap_a(mut bb: Box<Box<Pair>>, fresh: String) -> (String, Box<Box<Pair>>) {
    let old = bb.a;
    bb.a = fresh;
    (old, bb)
}

fn main() {
    let bb = Box::new(Box::new(Pair { a: String::from("1"), b: String::from("2") }));
    let _ = swap_a(bb, String::from("3"));
}
