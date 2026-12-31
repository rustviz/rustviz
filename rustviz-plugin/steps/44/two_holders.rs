#![allow(unused)]

struct Book { n: u8 }

impl Book {
    fn n(&self) -> &u8 { &self.n }
}

fn copies(mut b: Book) {
    let p = b.n();
    let q = p;
    let a = p;
    let c = q;
}

fn saved(mut b: Book) {
    let r = b.n();
    let q = r;
}

fn together(b: Book) {
    let r = b.n(); let q = r;
}
