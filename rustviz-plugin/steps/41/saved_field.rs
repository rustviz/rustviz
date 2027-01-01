#![allow(unused)]

struct Title(u8, String);

impl Title {
    fn word(&self) -> &String {
        &self.1
    }
}

fn read(t: Title) {
    let v = &t;
    let r = v.word();
    let z: &str = r;
    println!("{z}");
    let moved = t;
}
