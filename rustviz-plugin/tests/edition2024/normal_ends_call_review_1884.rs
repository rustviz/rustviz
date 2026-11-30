use std::cell::Cell;

fn bump(c: &Cell<i32>) -> i32 {
    c.set(c.get() + 1);
    c.get()
}

fn interior_mutation() -> i32 {
    let cell = Cell::new(0);
    let later = &cell;
    let result = { let earlier = &cell; bump(earlier) + bump(later) };
    result
}

fn switch_elsewhere(flag: bool) -> usize {
    if flag { println!("before"); }
    let vec1 = vec![String::from("rust")];
    let x1 = &vec1[0];
    let result = { let y1 = &vec1; y1.len() + x1.len() };
    result
}

fn switch_arm(flag: bool) -> usize {
    if flag {
        let vec2 = vec![String::from("rust")];
        let x2 = &vec2[0];
        let result = { let y2 = &vec2; y2.len() + x2.len() };
        result
    } else {
        0
    }
}

fn test(_: &String) -> bool { true }

fn nested_caller_release(m: &mut String, outer: bool, inner: bool) {
    if outer {
        let r = &*m;
        if inner && test(r) {
            println!("yes");
        } else {
            println!("skip");
        }
    } else {
        m.push('a');
    }
}
