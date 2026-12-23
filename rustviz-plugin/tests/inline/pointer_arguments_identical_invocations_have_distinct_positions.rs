fn compare(a:i32,b:i32) {
    let _ = (std::ptr::eq(&a, &b), std::ptr::eq(&a, &b));
}
