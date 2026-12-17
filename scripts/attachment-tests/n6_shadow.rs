fn choose(s: String, c: bool) -> String {
    let s = if c {
        let n = s.len();
        println!("{n}");
        s
    } else {
        String::new()
    };
    s
}
