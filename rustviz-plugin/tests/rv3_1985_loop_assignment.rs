struct Pair {
    a: String,
    b: String,
}

fn replace_pair() {
    let mut p = Pair { a: String::from("original a"), b: String::from("original b") };
    let moved = [p.a];
    for _ in 0..2 {
        p = Pair { a: String::from("replacement a"), b: String::from("replacement b") };
    }
}

fn consume_iterator(mut v: Vec<String>) {
    for e in v {
        v = vec![e];
    }
}
