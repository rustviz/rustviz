// shape: loops: a reference repointed at the bottom of a loop and read at its top.
// Found by str8 (CR50).
fn first<'a>(s: &'a mut String) -> &'a mut String {
    s
}

fn repoint_bottom_read_top() {
    let a = String::from("a");
    let b = String::from("b");
    let mut r = &a;
    for i in 0..2 {
        println!("{}", r);
        if i == 0 {
            r = &b;
        }
    }
}

fn reborrow_bottom_ends_at_top() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let mut r = &mut a;
    let mut w = &mut *r;
    for i in 0..2 {
        println!("{}", w);
        if i == 0 {
            r = &mut b;
            w = first(r);
        }
    }
}

fn repoint_top_reborrow_bottom() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let mut r = &mut a;
    for i in 0..2 {
        if i == 1 {
            r = &mut b;
        }
        let s = &mut *r;
        println!("{}", s);
    }
}

fn main() {
    repoint_bottom_read_top();
    reborrow_bottom_ends_at_top();
    repoint_top_reborrow_bottom();
}
