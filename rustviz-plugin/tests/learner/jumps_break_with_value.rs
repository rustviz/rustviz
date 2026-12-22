fn main() {
    let mut words = vec![String::from("cat"), String::from("horse"), String::from("ox")];
    let mut tries = 0;
    let long = loop {
        tries += 1;
        let Some(w) = words.pop() else {
            break String::from("none");
        };
        if w.len() > 3 {
            break w;
        }
        println!("{w} is short");
    };
    println!("{long} after {tries}");
    println!("{words:?}");
}
