struct Pair {
    a: String,
    b: String,
}

fn merge(bb: &mut Box<Box<Pair>>) {
    let ra = &mut bb.a;
    let rb = &mut bb.b;
    ra.push_str(rb);
    rb.clear();
}
