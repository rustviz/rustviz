use std::fmt::Debug;

struct Drawer<T> {
    content: Option<T>,
}

impl<T: Debug> Drawer<T> {
    fn put(&mut self, item: T) {
        if let Some(old) = &self.content {
            println!("throwing out {:?}", old);
        }
        self.content = Some(item);
    }

    fn look(&self) -> Option<&T> {
        self.content.as_ref()
    }
}

fn main() {
    let mut drawer = Drawer { content: None };
    let sock = String::from("red sock");
    drawer.put(sock);
    drawer.put(String::from("glove"));

    let seen = drawer.look();
    println!("in the drawer: {:?}", seen);
    let content = drawer.content;
    println!("taken out: {:?}", content);
}
