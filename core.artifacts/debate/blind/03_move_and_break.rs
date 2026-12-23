fn send(s: String, tries: &[bool]) {
    for ok in tries {
        println!("trying {s}");
        if *ok {
            drop(s);
            break;
        }
    }
    println!("done");
}
