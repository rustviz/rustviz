trait Priced {
    fn price(&self) -> u32;
}

struct Book {
    title: String,
    cents: u32,
}

impl Priced for Book {
    fn price(&self) -> u32 {
        self.cents
    }
}

fn cheaper<'a, T: Priced>(first: &'a T, second: &'a T) -> &'a T {
    if first.price() <= second.price() {
        first
    } else {
        second
    }
}

fn main() {
    let novel = Book {
        title: String::from("Night Train"),
        cents: 1299,
    };
    let comic = Book {
        title: String::from("Space Cat"),
        cents: 799,
    };
    let choice = cheaper(&novel, &comic);
    println!("buy {} for {} cents", choice.title, choice.price());
}
