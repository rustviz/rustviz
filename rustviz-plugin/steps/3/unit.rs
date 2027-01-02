#![allow(unused)]

fn last(a: (), b: ()) -> () { b }

fn unit(mut a: (), mut b: ()) {
    let answer = last(
        (a = (
            b = ())),
        (
            ()
        )
    );
    a = (
        a = b
    );
    b
}
