struct Pair {
    a: String,
    b: String,
}

fn append_b_to_a(bb: &mut Box<Box<Pair>>) {
    match ***bb {
        Pair { ref mut a, ref b } => {
            a.push_str(b);
        }
    }
}
