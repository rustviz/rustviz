#![allow(unused)]

fn check_in(mut name: String, letter: char) {
    let desk = &mut name;
    let flag = &letter;
    let short = desk.trim();
    match *flag {
        'A' => println!("{short}"),
        _ => {}
    }
    name.push('!');
}
