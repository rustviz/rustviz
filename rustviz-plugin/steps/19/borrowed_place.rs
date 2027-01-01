#![allow(unused)]

fn pointer(r: &mut String) {
    let old = &mut *r;
    println!("{}", r);
}

fn string(r: &mut String) {
    let old = &mut *r;
    let view = &*r;
    println!("{view}");
}

fn stays(r: &mut String) {
    let view = &*r;
    println!("{r}");
    println!("{view}");
}

fn separate(r: &mut String) {
    let view = &*r;
    see(
        &*r,
        1
    );
    println!("{view}");
}

fn together(r: &mut String) {
    let view = &*r;
    println!("{r} {view}");
}

fn add(p: &mut i32, n: i32) {
    *p += n;
}

fn waiting(r: &mut i32) {
    let q = &*r;
    add(r, {
        *q
    });
}

fn see(text: &String, n: i32) {
    println!("{n} {text}");
}
