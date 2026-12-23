pub fn join_after_break(mut a: String, take_borrow: bool) {
    let mut q = None;
    'outer: {
        if take_borrow {
            q = Some(&a);
            break 'outer;
        }
        {
            a.clear();
        }
    }
    std::hint::black_box(q);
    a.clear();
}
