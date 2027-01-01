#![allow(unused)]
fn read(s: &String, n: i32) {}
fn write(s: &mut String, n: i32) {}
fn take(s: String) {}

fn waiting(c: bool, mut s: String) {
    if c {
        read(&s, {
            let x = 1;
            x
        });
    } else {
        write(&mut s, {
            let y = 2;
            y
        });
    }
    take(s);
}
