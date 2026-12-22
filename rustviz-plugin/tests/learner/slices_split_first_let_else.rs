fn main() {
    let words = vec![String::from("move"), String::from("left")];
    let Some((command, arguments)) = words.split_first() else {
        println!("nothing to do");
        return;
    };
    for argument in arguments {
        println!("{command} {argument}");
    }
    drop(words);
}
