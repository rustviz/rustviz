fn take(v: Vec<String>, s: &String) {
    for _ in 0..2 {
        if let Some(x) = v.first() && s.is_empty() {
            let mut v2 = vec![String::from("rust"), String::from("ab")];
            let m = v2.iter_mut().next().unwrap();
        }
    }
}
