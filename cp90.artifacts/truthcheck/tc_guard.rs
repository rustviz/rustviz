fn f(s: Option<String>, b: bool) {
    match s {
        Some(ref x) if b => {
            println!("{x}");
        }
        _ => {}
    }
}
