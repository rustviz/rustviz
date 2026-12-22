fn drain(mut v: Vec<u32>, s: String) -> Option<String> {
    loop {
        let x = v.pop()?;
        println!("{x}");
        if v.is_empty() {
            break;
        }
    }
    let t = s;
    Some(t)
}
