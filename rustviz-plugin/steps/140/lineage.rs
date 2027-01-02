#![allow(unused)]
struct Book { title: String }
struct Bag { book: Book }
struct Pack { bag: Bag }
struct Pair { left: Pack, right: Pack }
fn show(s:&String) {}
fn send(s:String) {}
fn parcel(p: Pack) {}
fn give(p: Book) {}
fn see(p:&Book) {}
fn borrow(p:&Pack) {}
fn open(p:&mut String) {}

fn leaf(p: Pack, c: bool) {
    if c { send(p.bag.book.title); }
}

fn parent(p: Pack, c: bool) {
    if c { give(p.bag.book); }
}

fn reader(p: Pack, c: bool) {
    let x = &p.bag.book.title;
    if c {
        show(x);
    }
}

fn look(p: Pack, c: bool) {
    let x = &p.bag.book;
    if c { see(x); }
}

fn writer(mut p: Pack, c: bool) {
    let x = &mut p.bag.book.title;
    if c { open(x); }
}

fn sent(p: Pack, c: bool) {
    let r;
    if c {
        r = &p.bag.book.title;
    } else {
        r = &p.bag.book.title;
    }
    show(r);
}

fn copy(p: Pack, c: bool) {
    let x = &p.bag.book.title;
    let y = x;
    if c {
        show(x);
    } else {
        show(y);
    }
    parcel(p);
}

fn point(p: Pack, c: bool) {
    let q = &p.bag.book;
    let r = &q.title;
    if c {
        show(r);
    } else {
        see(q);
    }
    borrow(&p);
}

fn fresh(p: Pair, c: bool) {
    let keep = &p.right.bag.book.title;
    if c {
        send(p.left.bag.book.title);
    } else {
        give(p.left.bag.book);
    }
    show(keep);
}

fn sibling(p: Pair, c: bool) {
    if c {
        show(&p.left.bag.book.title);
    }
    send(p.right.bag.book.title);
    parcel(p.left);
}

fn take(p: Pair, c: bool) {
    match c {
        true => {
            let Pack { bag: Bag { book: Book { title } } } = p.left;
            send(title);
        }
        _ => (),
    }
}

fn due(p: Pair, c: bool) {
    let q;
    match c {
        true => q = &p.left.bag.book.title,
        false => q = &p.right.bag.book.title,
    }
    show(q);
}

fn close(mut p: Pair, c: bool) {
    if c {
        give(p.left.bag.book);
    }
    p.right.bag.book.title = String::new();
}

fn refill(mut p: Pair, b: Book, c: bool) {
    if c {
        send(p.right.bag.book.title);
    }
    p.right.bag.book = b;
}

fn nested(p: Pair, c: bool) {
    if c {
        let Pair { left: Pack { bag: Bag { book: Book { title } } }, .. } = p;
        send(title);
    }
}

fn selected(mut p: Pack, old: String, c: bool) {
    p.bag.book.title = if c { old } else { String::new() };
}

fn again(mut p: Pack, s: String, c: bool) {
    if c {
        send(p.bag.book.title);
        p.bag.book.title = s;
    }
    p.bag.book.title = String::new();
}

fn fields(mut p: (Pair, i32), b: Pair, c: bool) {
    if c {
        send(p.0.left.bag.book.title);
    } else {
        parcel(p.0.right);
    }
    p.0 = b;
}
