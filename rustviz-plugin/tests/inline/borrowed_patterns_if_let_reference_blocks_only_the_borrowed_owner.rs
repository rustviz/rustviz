pub fn f(mut maybe: Option<String>) {
    if let Some(s) = &maybe {
        println!("{s}");
    }
    if let Some(ref s) = maybe {
        println!("{s}");
    }
    maybe = None;
}
