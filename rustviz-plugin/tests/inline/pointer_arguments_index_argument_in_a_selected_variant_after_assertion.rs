fn compare(values: Vec<i32>, run: bool, n: i32) {
    if !run {
        return;
    }
    assert!(n != 0);
    assert!(n != 1);
    assert!(n != 2);
    assert!(n != 3);
    assert!(n != 4);
    if let Some(first) = values.first() {
        assert!(std::ptr::eq(first, &values[0]));
    }
}
