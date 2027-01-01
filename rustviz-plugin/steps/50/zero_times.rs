#![allow(unused)]
fn nothing(c: bool) {
    let list: Vec<u8> = vec![];
    if c { println!("{list:?}"); }
}

fn written(c: bool) {
    let list = vec![{ let n = 3; n }];
    if c { println!("{list:?}"); }
}

fn zero(c: bool) {
    let list = vec![2; 0];
    if c { println!("{list:?}"); }
}

fn beside(c: bool, s: String) {
    if c { drop(s); }
}
