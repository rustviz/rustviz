#![allow(unused)]
fn length(c: bool, list: Vec<String>) {
    if c { println!("{list:?}"); }
    let n = list.len();
    println!("{}", n);
}

fn together(c: bool, list: Vec<String>) {
    if c { println!("{list:?}"); }
    println!("{}", list.len());
}

fn both(c: bool, list: Vec<String>) {
    let n = list.len();
    if c {
        println!("{}", n);
    } else {
        println!("{}", list.len());
    }
}

fn text(c: bool, n: u8) {
    println!("{}", n);
    let word = if c {
        format!("{sum}", sum = n + 1)
    } else {
        String::new()
    };
}
