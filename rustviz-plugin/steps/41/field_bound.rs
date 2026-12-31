#![allow(unused)]

struct Key { n: u8 }

impl Key {
    fn get<'a>(&'a self, y: &'a u8) -> &'a u8 {
        &self.n
    }
}

fn read(k: Key, mut y: u8) {
    let r = k.get(&y);
    let last = r;
    y = 0;
    let moved = k;
}
