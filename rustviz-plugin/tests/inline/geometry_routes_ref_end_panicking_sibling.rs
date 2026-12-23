fn panics_in_else(o: Option<i32>, s: &mut String) {
    let m = &mut *s;
    let Some(x) = o else {
        println!("{}", s);
        panic!("none");
    };
    m.push_str(&x.to_string());
}
