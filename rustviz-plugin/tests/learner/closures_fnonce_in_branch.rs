fn main() {
    let names = vec![String::from("Ann"), String::from("Bob")];
    let verbose = names.len() > 1;
    let finish = || {
        let text = names.join("+");
        drop(names);
        text
    };
    if verbose {
        let text = finish();
        println!("{text}");
    } else {
        println!("quiet");
    }
}
