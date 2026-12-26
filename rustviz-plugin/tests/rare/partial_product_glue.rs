struct Key;

fn named(p: (Key, Key, String), c: bool) {
    if c { drop(p.0); } else { drop(p.1); }
    drop(&p.2);
}

fn unseen(p: (Key, (Key, String), Vec<u8>)) {
    drop(p.1.0);
}

fn replace(mut p: (Key, String), next: (Key, String)) {
    drop(p.0);
    p = next;
    drop(&p.1);
}

fn maybe(p: (Key, String), c: bool) {
    if c { drop(p.0); } else { drop(p); }
}

struct Holder<'a>(&'a mut String);
impl Drop for Holder<'_> {
    fn drop(&mut self) {
        self.0.push('!');
    }
}

fn keep(s: &mut String, t: &mut String, c: bool) {
    let pair = (Key, Holder(s), Holder(t));
    if c { drop(pair.0); }
}

fn overwrite<'a>(s: &'a mut String, t: &'a mut String) {
    let mut pair = (Key, Holder(s));
    drop(pair.0);
    pair = (Key, Holder(t));
    s.clear();
    drop(&pair.1);
}

fn main() {}
