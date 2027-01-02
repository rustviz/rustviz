fn sometimes(c: bool, mut a: i32) {
    let r = &mut a;
    let n = if c {
        let view = &a; 1
    } else { 2 }
    ;
}

fn always(c: bool, mut a: i32, mut b: i32) {
    let r = if c { &mut a } else { &mut b };
    let view = &a;
    let n = 1;
}

fn together(c: bool, mut a: i32, mut b: i32) {
    let r = if c { &mut a } else { &mut b };
    let x = &a; let y = &b;
    let n = 1;
}
