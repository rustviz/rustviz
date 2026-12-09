// fubatch1 item 3 (rtfix1 F3 for `while` and `loop`): the line below a
// loop's closing brace stands for the paths that leave the loop (the
// `break` that stored a reference in target, the `while`'s false test),
// never for the path going round (target still None there).
fn while_keep(words: &Vec<String>) {
    let mut target: Option<&String> = None;
    let mut i = 0;
    while i < words.len() {
        if words[i].len() > 1 {
            target = Some(&words[i]);
            break;
        }
        i += 1;
    }
    println!("{:?}", target);
}

fn loop_keep(words: &mut Vec<String>) {
    let mut target: Option<&mut String> = None;
    let mut i = 0;
    loop {
        if i >= words.len() { break; }
        if words[i].len() > 1 {
            target = Some(&mut words[i]);
            break;
        }
        i += 1;
    }
    println!("{:?}", target);
}

fn main() {
    let mut v = vec![String::from("a"), String::from("bb")];
    while_keep(&v);
    loop_keep(&mut v);
}
