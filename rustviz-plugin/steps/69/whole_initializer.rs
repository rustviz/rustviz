fn choose(c: bool, a: String, b: String) {
    let r = if c {
        &a
    } else {
        &b
    };
    println!("{a}");
}

fn share(c: bool, a: i32, b: i32) {
    let r = match c {
        true => &a,
        false => &b,
    };
    let copy = true;
}

fn grouped(année: i32) {
    let r = (
        &année
    );
    let x = année;
}

fn ungrouped(café: i32) {
    let r =
        &café;
    let x = café;
}

fn replace(stock: &mut i32, r#type: i32) {
    let r = &mut *stock;
    *r =
        r#type;
    let after = *stock;
}

fn later(c: bool, mut a: i32, b: i32, coût: i32) {
    let r = &mut a;
    if c {
        *r =
            coût;
    } else {
        *r = (
            b
        );
    }
    let after = a;
}
