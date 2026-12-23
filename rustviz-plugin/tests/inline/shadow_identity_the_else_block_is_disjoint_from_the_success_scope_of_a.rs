fn f(a: Option<String>, b: Option<String>) {
    if let Some(x) = a && let Some(mut x) = b && x.len() > 0 {
        x.clear();
        drop(x);
    } else {
        let x = String::new();
        drop(x);
    }
}
