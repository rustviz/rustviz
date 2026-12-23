pub fn f(mut p: (Option<String>, String)) {
    if let (Some(ref t), _) = p {
        p.1.clear();
        println!("{t}");
    }
}
