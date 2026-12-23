fn f(mut first: String, second: String) {
    let mut cur = (&first, 0);
    cur.0 = &second;
    let _ = cur.0.len();
    first.push('!');
}
