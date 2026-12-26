// Two roles on the same row of the same column.
fn write_first<'a>(mut r: &'a mut String, next: &'a mut String, t: String) {
    r.clear();
    *r = t; r = next;
    r.clear();
}

fn bind_first<'a>(mut r: &'a mut String, next: &'a mut String, t: String) {
    r.clear();
    r = next; *r = t;
    r.clear();
}

fn choice<'a>(mut r: &'a mut String, next: &'a mut String, t: String, b: bool) {
    r.clear();
    if b { r = next; } else { *r = t; }
    r.clear();
}

fn receive<'a>(r: &mut &'a String, next: &'a String) {
    println!("{}", **r);
    *r = next;
    println!("{}", **r);
}

fn final_use(r: &mut String, t: String) {
    r.clear();
    *r = t;
}

fn access(r: &mut i32, n: i32) {
    let a = *r;
    *r = n;
    let b = *r;
    let c = *r;
}

fn main() {}
