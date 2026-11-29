fn inspect(_: &i32) {}

fn empty_else() {
    for i in 0..5 {
        if i == 3 {
            break;
        } else {}
        inspect(&i);
    }
}

fn break_in_else() {
    for i in 0..5 {
        if i != 3 {
        } else {
            break;
        }
        inspect(&i);
    }
}

fn read_before_break(x: i32) {
    for i in 0..5 {
        if i == 3 {
            inspect(&x);
            break;
        }
        inspect(&x);
    }
}

fn arm_local_before_break() {
    for i in 0..5 {
        if i == 3 {
            let n = 1;
            std::hint::black_box(n);
            break;
        }
        inspect(&i);
    }
}
