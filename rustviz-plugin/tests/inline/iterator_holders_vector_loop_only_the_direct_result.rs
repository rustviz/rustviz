fn f() {
    for x in vec![String::new()] {
        drop(x);
    }
    for x in vec![String::new()].into_iter() { drop(x); }
    let values = vec![String::new()];
    for x in values { drop(x); }
    for x in &vec![String::new()] { println!("{x}"); }
    use std::vec as values;
    for x in values![String::new()] { drop(x); }
    macro_rules! vec { () => { Vec::<String>::new() } }
    for x in vec![] { drop(x); }
}
