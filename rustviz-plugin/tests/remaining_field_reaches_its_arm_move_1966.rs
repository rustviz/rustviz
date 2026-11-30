struct Pair {
    left: String,
    right: String,
}

fn consume_fields(flag: bool, pair: Pair) {
    drop(pair.left);
    if flag {
        std::hint::black_box(pair.right.len());
        drop(pair.right);
    } else {
        std::hint::black_box(pair.right.len());
        drop(pair.right);
    }
}
