#![allow(unused)]

struct Book(u32);
type Shelf = Vec<Box<Book>>;
type Position = (usize, bool);

fn keep(p: Position) -> Position {
    p
}

fn reserve(mut slot: Position) {
    let saved = &slot;
    slot;
    let here = saved;
    slot = keep(slot);
    keep(keep(slot));
}

fn empty(mut shelf: Shelf) -> Shelf {
    let previous = shelf;
    shelf = Shelf::new();
    previous;
    shelf
}

fn wrap(book: Book) -> Box<Box<Book>> {
    Box::new(Box::new(book))
}

fn spare(mut label: Option<Book>, other: Option<Book>) {
    label = other;
    { let t = label; t };
    Shelf::new();
}

fn refill(mut items: Shelf) {
    let before = &items;
    items = Shelf::new();
    let now = &items;
}
