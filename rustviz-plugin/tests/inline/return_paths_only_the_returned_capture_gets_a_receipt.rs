fn f() {
    let left = String::from("a");
    let right = String::from("b");
    let pick = || {
        let _ = &left;
        &right
    };
    let _ = pick();
}
