fn f(mut a: String) {
    let mut run = || {
        a.clear();
        let a = "hi";
        let n = a.len();
    };
    let a = "abc";
    run();
    let y = a.len();
}
