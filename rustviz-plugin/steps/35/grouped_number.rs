#![allow(unused)]
fn read(s: &String) -> u8 { 1 }

fn number(n: u8, mut s: String) -> u8 {
    let page = (
        match (n
        ) {
            1 => (read(&s)
            ),
            _ => (
                2
            ),
        }
    );
    page
}

fn other(c: bool, n: u8) -> u8 {
    if c {
        (1
        )
    } else {
        (n + 1
        )
    }
}
