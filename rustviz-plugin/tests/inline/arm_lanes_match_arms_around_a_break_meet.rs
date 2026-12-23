fn match_arm(mut v: Vec<String>, tags: &[u8]) {
    for t in tags {
        match t {
            0 => v.push(String::from("zero")),
            1 => {
                v.clear();
                break;
            }
            _ => v.push(String::from("more")),
        }
    }
    drop(v);
}
