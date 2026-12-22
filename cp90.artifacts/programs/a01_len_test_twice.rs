fn take(mut v: Vec<u32>, s: String) {
    if v.is_empty() {
        return;
    }
    v.pop();
    if v.is_empty() {
        let t = s;
        println!("{t}");
    }
}
