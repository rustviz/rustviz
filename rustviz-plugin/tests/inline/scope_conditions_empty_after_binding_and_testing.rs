pub fn f(o: Option<String>, n: i32) {
    if let Some(s) = o && n > 0 {
        let t = s;
        println!("{t}");
    }
}
