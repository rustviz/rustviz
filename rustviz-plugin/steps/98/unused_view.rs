#![allow(unused)]

fn whole(mut a: String) {
    identity(
        &mut a
    );
    a.push('!');
}

fn identity(x: &mut String) -> &mut String {
    x
}

fn part(mut a: String) {
    let p = &mut a;
    p.trim(
    );
    a.push('!');
}
