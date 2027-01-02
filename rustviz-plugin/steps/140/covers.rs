#![allow(unused)]
struct Book { title: String }
struct Bag { book: Book, key: i32 }
struct Boxed { bag: Bag }
struct Tag { id: u32 }
struct Note { name: String, tag: Tag }
struct Extra { note: Note }
struct Only { note: Note }
struct Envelope { value: Only }
struct Leaf { book: Book }
struct Nest { left: Leaf, right: Leaf }
struct Page { name: String }
struct Item { page: Page }
struct Parcel { item: Item }

fn see(s: &String) {}
fn read(p: &Book) {}
fn send(t: String) {}
fn give(b: Book) {}
fn take(p: Note) {}
fn fresh() -> String { String::new() }

fn title(mut b: Bag, s: String, c: bool) {
    if c { see(&b.book.title); }
    b.book.title = s;
    read(&b.book);
}

fn left(mut n: Nest, s: String, c: bool) {
    if c {
        n.left.book.title = s;
    } else {
        n.left.book = n.right.book;
    }
}

fn at_depth(mut p: Parcel, c: bool) {
    if c {
        p.item.page.name = fresh();
    }
}

fn after(mut p: Parcel, s: String, c: bool) {
    if c { see(&s); }
    p.item.page.name = s;
}

fn latest(mut b: Boxed, n: String, c: bool) {
    if c { see(&n); }
    b.bag.book.title = n;
}

fn repeat(mut x: Extra, y: Note, c: bool) {
    if c { take(x.note); }
    x.note = y;
}

fn second(mut x: Envelope, y: Note, c: bool) {
    if c { take(x.value.note); }
    x.value.note = y;
}

fn independent(mut n: Nest, c: bool, s: String) {
    if c { give(n.left.book); }
    n.right.book.title = s;
}
