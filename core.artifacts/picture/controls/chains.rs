fn see(_: &String) {}

fn two_arms(flag: bool, mut text: String) {
    let refs = [&text];
    let r = refs[0];
    let both = r;
    if flag {
        see(r);
    } else {
        see(r);
    }
    see(both);
    text.clear();
}

fn in_order(mut text: String) {
    let refs = [&text];
    let r = refs[0];
    let both = r;
    see(r);
    see(both);
    text.clear();
}
