fn touch(book: &mut String) {}
fn change(page: &mut i32) {}
fn read(book: &String) {}

fn move_a_reference(ready: bool) {
    let mut first = String::new();
    let mut second = String::new();
    let mut r = &mut first;
    while ready {
        let m = r;
        touch(m);
        r = &mut second;
    }
    touch(r);
}

fn move_then_replace(ready: bool, mut first: String, mut second: String) {
    let mut r = &mut first;
    while ready {
        let m = r;
        r = &mut second;
    }
    touch(r);
}

fn read_a_page(ready: bool, mut a: i32, mut b: i32) {
    let mut r = &mut a;
    while ready {
        let next = r;
        change(next);
        r = &mut b;
    }
    change(r);
}

fn replace_then_use(ready: bool, mut a: String, mut b: String) {
    let mut r = &mut a;
    while ready {
        let m = r;
        touch(m);
        r = &mut b;
        touch(r);
    }
}
