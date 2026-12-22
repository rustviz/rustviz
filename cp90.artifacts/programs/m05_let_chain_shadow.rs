fn guard(o: Option<u32>, n: u32, s: String) -> String {
    match o {
        Some(n) if n > 3 => String::new(),
        Some(_) => {
            println!("{n}");
            s
        }
        None => String::new(),
    }
}
