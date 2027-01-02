#![allow(unused)]

fn punctuate(code: u8, mut text: String) {
    let late = &text;
    let flag = &code;
    let early = &text;
    match *flag {
        2 => println!("{early}"),
        0 => text.push('!'),
        _ => println!("{late}"),
    }
}
