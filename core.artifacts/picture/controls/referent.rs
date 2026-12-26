fn replace(mut source: String, value: String) {
    let r = &mut source;
    *r = value;
    r.clear();
    drop(source);
}

fn replace_with_result(r: &mut String) {
    r.clear();
    *r = String::new();
    r.clear();
}

fn counter(mut n: u32, value: u32) {
    let r = &mut n;
    *r = value;
    *r += 1;
}

fn rebind<'a>(mut r: &'a mut String, from: &'a mut String) {
    r.clear();
    r = from;
    r.clear();
}

fn twice(first: &mut &mut String, second: String) {
    first.clear();
    **first = second;
    first.clear();
}

fn main() {}
