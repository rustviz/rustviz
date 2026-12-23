fn f<T>(value: T, update: fn(&T)) -> T {
    let r = &value;
    update(&value);
    update(r);
    value
}
fn example() {
    let _ = f(std::cell::Cell::new(0), |c| c.set(1));
}
