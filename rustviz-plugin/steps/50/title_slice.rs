#![allow(unused)]

struct Caption(u8, String);

impl Caption {
    fn title<'a>(&'a self) -> &'a str {
        return
            &self.1
    }
}

fn show(c: &Caption) -> &str {
    c.title()
}
