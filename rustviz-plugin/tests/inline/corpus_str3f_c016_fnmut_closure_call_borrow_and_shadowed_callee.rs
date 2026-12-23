fn shadowed_fnmut() {
    let mut a = vec![1];
    let mut c = || a.push(2);
    c();
    let mut b = vec![3];
    let mut c = || b.push(4);
    c();
}
