#![allow(unused)]

struct Page {
    left: String,
    right: String,
}
impl Drop for Page {
    fn drop(&mut self) { self.left.clear(); }
}
struct Note { name: String, code: u8 }
struct Ticket { n: u8 }
impl Drop for Ticket {
    fn drop(&mut self) {}
}
struct Inside { page: Page, note: Note }
struct Cover { inside: Inside, tag: String, ticket: Ticket }
impl Drop for Cover {
    fn drop(&mut self) {}
}
struct Entry { book: Cover, title: String }
enum Mail { New(String, Inside), Old(Entry), Other }
fn title() -> String { String::new() }
fn read(n: &String) {}
fn file(c: Page) {}
fn send(s: String) {}
fn deliver(c: Cover) {}
fn issue() -> Ticket { Ticket { n: 1 } }
fn fresh() -> Page { Page { left: title(), right: title() } }
fn idle(s: &mut String) {}
fn replace(x: &mut Page, y: Page) { *x = y; }

fn inner(mut f: Cover, note: Note) {
    f.inside.note = note;
    f.inside.note.name = title();
    f.ticket.n = 5;
}

fn different(mut f: Cover) {
    let first = &f.inside.page.left;
    f.inside.page.right = title();
    read(first);
}

fn leaf(mut e: Entry, c: bool) {
    if c { send(e.title); }
    let text = &e.book.inside.note.name;
    e.book.inside.page = fresh();
    read(text);
}

fn direct(mut f: Cover, c: bool) {
    f.inside.page = if c { fresh() } else { fresh() };
}

fn all(mut first: Cover, x: Inside) {
    first.inside = x;
    first.ticket = issue();
}

fn moved(mut e: Entry, c: bool, g: Entry) {
    if c { deliver(e.book); }
    e.book = g.book;
    e.book.inside.page.left = g.title;
    send(e.title);
}

fn twice(mut p: Page, q: Page) {
    let a = &p.left;
    read(a);
    p.left = title();
    let b = &p.right;
    read(b);
    p = q;
}

fn variant(mut mail: Mail, c: bool) {
    match mail {
        Mail::New(first, Inside { ref mut page, note }) => {
            if c { replace(page, fresh()); }
            read(&page.left);
            send(first);
        }
        Mail::Old(Entry { title, .. }) => send(title),
        _ => (),
    }
}

fn whole(mut m: Mail, c: bool, n: Mail) {
    if c {
        if let Mail::New(to, Inside { page, .. }) = m {
            file(page);
            send(to);
        }
    }
    m = n;
}

fn outer(mut m: Mail, x: Page) {
    if let Mail::Old(Entry {
        book: Cover { inside: Inside { ref mut page, .. }, .. },
        title,
    }) = m {
        send(title);
        *page = x;
    }
}

fn project(mut m: Mail) {
    if let Mail::Old(Entry {
        book: Cover { inside: Inside { page: Page { ref left, ref mut right }, .. }, .. },
        title,
    }) = m {
        read(left);
        idle(right);
        send(title);
    }
}

fn separated(mut e: Entry, c: bool, d: bool) {
    if c {
        send(e.title);
    } else {
        deliver(e.book);
    }
    if d { e.title = title(); }
}

fn tuple(mut x: (Cover, Page, String)) {
    let pair = &x.0.inside.page.right;
    x.0.inside.page.left = x.2;
    read(pair);
    file(x.1);
}

fn uninit(mut x: Page, c: bool, q: Entry) {
    file(x);
    if c { x = fresh(); }
    x = fresh();
    x.right = q.title;
}

fn copy_only(c: bool, mut x: Entry) {
    if c {
        x.book.ticket.n = 4;
    } else {
        send(x.title);
    }
}
