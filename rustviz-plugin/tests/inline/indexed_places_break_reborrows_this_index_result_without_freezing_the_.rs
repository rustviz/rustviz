pub fn search(v: Vec<String>) {
    let mut i = 0;
    let found = loop {
        if v[i].len() == 2 {
            break &v[i];
        }
        i += 1;
    };
    println!("{found}");
}
