#![allow(unused)]

struct Page {
    title: String,
    body: String,
    number: usize,
}

fn size(s: &String) -> usize { s.len() }
fn increase(p: &mut Page) {}

impl Page {
    fn renumber(&mut self, n: usize) {}
}

fn send(mut p: Page, title: String) -> String {
    p.title = title;
    let r = &p.title;
    p.renumber(size(r));
    p.title
}

fn two(mut p: Page, title: String, body: String) {
    p.title = title;
    p.body = body;
    let r = &p.title;
    p.renumber(size(r) + size(&p.body));
    let k = 0;
}

fn erase(mut p: Page, body: String, next: Page) {
    p.body = body;
    let r = &p.body;
    let t = &mut p;
    *t = next;
    let old = p.body;
    p.body = p.title;
}

fn fresh(mut p: Page, title: String) -> String {
    let r = &mut p;
    *r = Page { title, body: String::new(), number: 1 };
    p.title = p.body;
    p.title
}

fn by_call(mut p: Page, title: String) {
    increase(&mut p);
    let r = &p.number;
    p.title = title;
    p.number = *r;
}

fn pending(mut p: Page, title: String) -> usize {
    p.number + {
        p.title = title;
        p.number
    }
}

fn old_grant(mut p: Page, a: String, b: String) {
    p.body = a;
    let r = &p.body;
    p.title = b;
    p.body = p.title;
    let k = 0;
}

fn disjoint(mut p: Page, title: String) {
    let r = &p.body;
    p.number = size(r);
    p.title = title;
    let text = p.body;
}

fn after_hole(mut p: Page, text: String) {
    let body = p.body;
    let r = &p.title;
    p.title = text;
    let k = 0;
    p.body = body;
    let q = p;
}

fn stale(mut p: Page) -> usize {
    p.number + {
        p.number = 42;
        p.number
    }
}
