#![allow(unused)]

struct File {
    name: String,
    text: String,
    index: u32,
}
impl Drop for File {
    fn drop(&mut self) { self.text.clear(); }
}
struct Handle { number: u32 }
impl Drop for Handle {
    fn drop(&mut self) {}
}
fn read(s: &String) {}
fn renumber(x: &mut u32) {}
fn file() -> File { File { name: String::new(), text: String::new(), index: 0 } }
fn keep(f: File) {}
fn post(h: Handle) {}
fn display(n: u32) {}
fn send(n: String) {}

fn show(f: File) {
    let File { ref name, index, .. } = f;
    display(index);
    read(name);
}

fn newer(mut f: File, n: String) {
    let text = &f.text;
    f.name = n;
    read(&f.name);
    read(text);
    keep(f);
}

fn replace(mut f: File, g: File) {
    let name = &f.name;
    read(name);
    f = g;
    read(&f.name);
}

fn amend(mut f: File, n: String) {
    let File { ref mut name, ref text, .. } = f;
    *name = n;
    read(text);
    read(name);
}

fn plain(mut h: Handle) {
    let n = h.number;
    h.number = n + 1;
}

fn lend(mut h: Handle) {
    renumber(&mut h.number);
}

fn taken(h: Handle, b: bool) {
    if b {
        post(h);
    }
}

fn discarded() {
    file();
}

fn after(mut f: File, n: String) {
    let mut q = &mut f;
    let name = &q.name;
    q.text = n;
    read(name);
}

fn whole(f: File) -> File {
    let x = f;
    x
}

fn assembled(n: String) {
    let x = File { name: n, text: String::new(), index: 1 };
    read(&x.name);
}

fn one(f: File) {
    match f {
        File { ref name, .. } => read(name),
    }
}

fn reserved(mut f: File) {
    let x = &f.name;
    read(x);
    f.name.push('!');
}

fn both(mut h: Handle, mut f: File) {
    let p = &h.number;
    read(&f.text);
    display(*p);
}

fn gone(mut f: File, g: File, n: String) {
    keep(f);
    f = g;
    f.name = n;
}

fn original(f: File) {
    let name = &f.name;
    let q = &f;
    read(name);
}
