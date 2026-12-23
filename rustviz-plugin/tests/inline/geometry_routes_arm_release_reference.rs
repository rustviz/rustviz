pub fn f() {
    let mut opt = Some(String::from("a"));
    match &mut opt {
        Some(x) => x.push('!'),
        None => {}
    }
    if let Some(y) = opt.as_mut() {
        *y = String::from("z");
    }
    println!("{:?}", opt);
}
