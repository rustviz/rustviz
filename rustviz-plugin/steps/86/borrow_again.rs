fn touch(book: &mut String) {}
fn change(page: &mut i32) {}
fn read(book: &String) {}

fn borrow_again(ready: bool, r: &mut String) {
    while ready {
        let m = &mut *r;
        touch(m);
        touch(r);
    }
}

fn give_the_type(ready: bool, r: &mut String) {
    while ready {
        let m: &mut String = r;
        touch(m);
        touch(r);
    }
}

fn use_the_new_address(ready: bool, mut book: String) {
    while ready {
        let r = &book;
        read(r);
        let m = &mut book;
        touch(m);
    }
}

fn pass_one_of_two_addresses(ready: bool, choose: bool, mut a: String, mut b: String) {
    let mut r = &mut a;
    while ready {
        if choose {
            let m = r;
            touch(m);
        } else {
            touch(r);
        }
        r = &mut b;
    }
    touch(r);
}
