pub fn f(y: String, k: bool) -> usize {
    let y = if k {
        let mut y = y;
        y.push('a');
        y
    } else {
        let y = y;
        y
    };
    y.len()
}
