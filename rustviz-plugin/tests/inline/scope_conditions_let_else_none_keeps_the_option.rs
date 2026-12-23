fn f(o: Option<String>) {
    let Some(ref s) = o else { return };
    let n = s.len();
}
