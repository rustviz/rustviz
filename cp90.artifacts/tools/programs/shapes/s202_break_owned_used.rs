fn search(names: &[String], wanted: String) -> bool {
    let mut found = false;
    for name in names {
        if *name == wanted {
            found = true;
            break;
        }
    }
    println!("{wanted}: {found}");
    found
}
