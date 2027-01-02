#![allow(unused)]

struct Entry {
    title: String,
    text: String,
}

struct Book(usize, Entry, String);

fn read(s: &String) {}
fn send(s: String) {}
fn store(entry: Entry) {}

fn rename(mut entry: Entry) {
    let Entry { text: mut draft, title: ref mut label } = entry;
    draft.push('.');
    label.push('!');
    entry.text = draft;
    store(entry);
}

fn take_last(book: Book) {
    let Book(code, .., author) = book;
    send(author);
    store(book.1);
}

fn keep(book: Book) {
    let Book(_,
        ref entry @ Entry { ref title, ref text },
        ..
    ) = book;
    read(text);
    read(title);
}

fn append(entry: &mut Entry) {
    let Entry { title, text } = entry;
    title.push('!');
    text.clear();
    entry.title.clear();
}

fn sum(amounts: &(i32, i32)) -> i32 {
    let &(price, tax) = amounts;
    price + tax
}

fn mark(title: String) {
    send(title);
    let _ = title;
}

fn no_test(book: Book) {
    let Book(_, ..) = book; let Book(..) = book;
    send(book.2);
    let Book(.., _) = book;
}

fn cite(flag: bool, title: String) {
    if flag {
        let ref first @ ref second = title;
        read(second);
        read(first);
    }
    send(title);
}

fn by_name(flag: bool, book: Entry) {
    if flag {
        let Entry { title: book, ref text } =
            book;
        read(text);
        send(book);
    } else {
        store(book);
    }
}
