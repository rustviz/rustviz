fn run(mut s: String, stop_at: i32) -> Option<usize> {
    let s2 = s;
    for i in 0..2 {
        if i == stop_at {
            return None;
        }
        s = String::from("ab");
    }
    Some(0)
}
