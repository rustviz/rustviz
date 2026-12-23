fn f(spare: String, route: u8) -> String {
    match route {
        0 => { return String::new(); }
        1 => return spare,
        _ => {}
    }
    println!("{}", spare);
    String::new()
}
