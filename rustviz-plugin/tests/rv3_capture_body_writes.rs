fn run(mut f: impl FnMut()) { f(); }

fn main() {
    let mut count = 0;
    let r = &mut count;
    run(move || {
        *r += 1;
    });
    assert_eq!(count, 1);
    let mut owned = 1;
    run(move || {
        owned += 1;
        assert_eq!(owned, 2);
    });
    assert_eq!(owned, 1);
}
