fn store_second<'a>(_: &mut &'a i32, second: &mut &'a &'a i32, src: &'a &'a i32) {
    *second = src;
}

fn main() {
    let a = 1;
    let b = 2;
    let init = &a;
    let q = &b;
    let mut first = &a;
    let mut second = &init;
    let m = &mut first;
    store_second(m, &mut second, &q);
    let mut change = || *m = &b;
    change();
    assert!(std::ptr::eq(first, &a));
    assert!(std::ptr::eq(second, &q));
}
