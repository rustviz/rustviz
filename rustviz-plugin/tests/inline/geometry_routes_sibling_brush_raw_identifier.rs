fn f(r#gen: String, c: bool) {
    let r#gen = if c {
        let r#gen = r#gen;
        r#gen
    } else {
        let mut r#gen = r#gen.clone();
        r#gen.push('r');
        r#gen
    };
    drop(r#gen);
}
