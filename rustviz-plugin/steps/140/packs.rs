#![allow(unused)]

struct Inbox {
    first: String,
    next: String,
}
impl Drop for Inbox {
    fn drop(&mut self) { self.first.clear(); }
}
struct Item { name: String, count: i32 }
struct Boxed { item: Item, other: String }
impl Drop for Boxed {
    fn drop(&mut self) {}
}
struct Note { id: u8 }
impl Drop for Note {
    fn drop(&mut self) {}
}
struct Pair { item: Inbox, tag: String }
struct Extra { pair: Pair, header: Note, count: i32 }
struct Chest { owner: Boxed, name: String }
struct Mail { name: String, note: Note }
fn read(s: &String) {}
fn send(s: String) {}
fn give(m: Inbox) {}
fn tag(id: u8) {}
fn keep(x: Extra) {}

fn name(p: Pair) {
    send(p.tag);
    read(&p.item.first);
}

fn message(p: Pair) {
    give(p.item);
    send(p.tag);
}

fn separate(mut p: Pair, q: Pair) {
    send(p.tag);
    p = q;
    give(p.item);
}

fn maybe(c: bool, p: Pair) {
    if c { send(p.tag); }
}

fn select(c: bool, p: Pair) {
    if c { send(p.tag); } else { give(p.item); }
}

fn latest(mut p: Pair, q: Pair) {
    give(p.item);
    p.item = q.item;
    p.item.first = q.tag;
}

fn reply(mut p: Pair, name: String) {
    let x = &p.item.next;
    p.item.first = name;
    read(x);
    send(p.tag);
}

fn keep_note(m: Mail) {
    send(m.name);
    tag(m.note.id);
}

fn two(mut p: Extra, x: Inbox) {
    let Extra { pair: Pair { item, tag }, header, .. } = p;
    p.pair.item = x;
    give(item);
    send(tag);
}

fn latest_pair(mut p: Extra, q: Pair) {
    send(p.pair.tag);
    p.pair = q;
    give(p.pair.item);
}

fn paths(mut p: Extra, c: bool, q: Extra) {
    if c {
        send(p.pair.tag);
    } else {
        give(p.pair.item);
    }
    p = q;
    keep(p);
}

fn path(mut p: Chest, x: String) {
    send(p.name);
    p.owner.item.name = x;
    read(&p.owner.other);
}

fn product(mut p: Chest, item: Item) {
    send(p.name);
    p.owner.item = item;
    read(&p.owner.item.name);
}

fn insert(mut p: Extra, c: bool, n: String) {
    let x = &p.pair.item.next;
    if c {
        p.pair.item.first = n;
    }
    read(x);
    send(p.pair.tag);
}

fn borrow(mut p: Pair) {
    let q = &mut p.item;
    send(p.tag);
    read(&q.first);
}

fn stack(p: Pair) {
    let x = p.item;
    let n = p.tag;
}

fn single(mut p: Pair, x: Inbox) {
    p.item = x;
    send(p.tag);
}

fn either(p: Pair, q: Pair, c: bool) {
    let x = if c { p.item } else { q.item };
    read(&x.first);
}

fn components(p: (Inbox, String)) {
    send(p.1);
}
