#![allow(unused)]

fn on_the_page(x: i32) {
    let mut s = String::new();
    let here; // rustviz: skip
    let also; // rustviz: skip
    {
        let pen = &mut s; // rustviz: skip
        here = &*pen;
        also = &*pen;
    }
    println!("{here} {also}");
    let y = x;
}

fn together(x: i32) {
    let mut s = String::new(); // rustviz: skip
    let here; // rustviz: skip
    let also; // rustviz: skip
    {
        let pen = &mut s; // rustviz: skip
        here = &*pen;
        also = &*pen;
    }
    println!("{here} {also}");
    let y = x;
}

fn lost(x: i32) {
    let mut s = String::new(); // rustviz: skip
    let old = &s;
    s.push_str("!");
    let y = x;
}

fn entry(p: &mut String) {
    let a = &mut *p; // rustviz: skip
    let b = &mut *a; // rustviz: skip
    b.push_str("!");
}
