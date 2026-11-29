fn view(value: &mut String) -> &String {
    value
}

fn stored_shared(c: bool) {
    let mut v = Vec::new();
    if c {
        let mut s = String::new();
        v.push(view(&mut s));
    }
}

fn nested_receivers(c: bool, d: bool) {
    let mut v = Vec::new();
    if c {
        let mut s = String::new();
        let p = &s;
        if d {
            v.push(p);
            s.clear();
        } else {
            v.push(p);
            println!("{v:?}");
            s.clear();
        }
    }
}

fn first<'a>(left: &'a String, _right: &'a String) -> &'a String {
    left
}

fn same_lender(c: bool) {
    let mut v = Vec::new();
    if c {
        let s = String::new();
        let r = &s;
        v.push(first(r, &s));
    }
}

struct Bucket<'a> {
    items: Vec<&'a str>,
}

fn sibling_slots(c: bool, d: bool) {
    {
        let mut bucket = Bucket { items: Vec::new() };
        if c {
            let s = String::new();
            bucket.items.push(s.as_str());
        }
    }
    {
        let mut bucket = Bucket { items: Vec::new() };
        if d {
            let s = String::new();
            bucket.items.push(s.as_str());
        }
    }
}

struct MutableSlot<'a> {
    reference: &'a mut String,
}

fn projected_jump(skip: bool) {
    let mut text = String::new();
    let slot = MutableSlot { reference: &mut text };
    'block: {
        if skip { break 'block; }
        drop(slot.reference);
    }
}

fn transferred_jump(skip: bool) {
    let mut text = String::new();
    let slot = MutableSlot { reference: &mut text };
    'block: {
        if skip { break 'block; }
        let shifted = slot.reference;
        drop(shifted);
    }
}

fn distinct_parents() {
    let mut left = String::new();
    let mut right = String::new();
    let mut handle = &mut left;
    let before = &*handle;
    before.len();
    handle = &mut right;
    let after = &*handle;
    after.len();
}

fn stored_on_both_arms(r: &String, choose: bool) {
    let mut refs = Vec::new();
    if choose {
        refs.push(r);
    } else {
        refs.push(r);
        refs[0].len();
    }
}

fn same_row_projected_jump(skip: bool) {
    let mut text = String::new();
    let slot = MutableSlot { reference: &mut text };
    'block: {
        if skip { break 'block; } drop(slot.reference);
    }
}

enum Route {
    Skip,
    Read,
}

fn read<T>(value: T) {
    std::hint::black_box(value);
}

fn caller_passes_the_incoming_reference(value: &String, route: Route) {
    match route {
        Route::Skip => println!("skip"),
        Route::Read => read(value),
    }
}

fn main() {}
