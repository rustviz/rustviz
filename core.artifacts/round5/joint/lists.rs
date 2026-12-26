fn three(t: [String; 3], i: u8) {
    match i {
        0 => { let [x,y,_] = t; drop((x,y)); }
        1 => { let [x,_,y] = t; drop((x,y)); }
        _ => { let [_,x,y] = t; drop((x,y)); }
    }
}

fn maybe(t: [String; 2], i: u8) {
    match i {
        0 => { let [x,_] = t; drop(x); }
        1 => { let [_,y] = t; drop(y); }
        _ => { let [x,y] = t; drop((x,y)); }
    }
}

fn intact_or_pair(t: [String; 3], c: bool) {
    if c {
        let [x, _, _] = t;
        drop(x);
    } else {
        let [_, y, _] = t;
        drop(y);
    }
}

fn many(t: [String; 3], i: u8) {
    match i {
        0 => { let [x,_,_] = t; drop(x); }
        1 => { let [_,x,_] = t; drop(x); }
        _ => { let [_,_,x] = t; drop(x); }
    }
}

fn sometimes_both(t: [String; 2], i: u8) {
    match i {
        0 => { let [x,_] = t; drop(x); }
        1 => { let [_,y] = t; drop(y); }
        _ => {}
    }
}
