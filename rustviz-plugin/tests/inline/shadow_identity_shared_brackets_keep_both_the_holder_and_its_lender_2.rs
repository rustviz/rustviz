fn f(x: &str, choose: bool) {
    let x = if choose {
        let mut x = x.to_owned();
        let x = &mut x;
        x.push('!');
        x.len()
    } else {
        let mut x = String::new();
        let mut x = &mut x;
        x.push_str("h");
        x.len()
    };
    let _ = x + 1;
}
