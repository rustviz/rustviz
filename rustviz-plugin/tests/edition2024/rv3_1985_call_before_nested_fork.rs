fn run(text: String) {
    let o = Some(text);
    if let Some(x) = &o && x.len() < 4 {
        if x.is_empty() && let Some(x2) = &o && x2.len() < 2 {
            let r = o.as_ref().unwrap();
            let r2 = x2;
        } else {
            let v = String::from("else");
        }
    } else {
        println!("{o:?}");
    }
}
