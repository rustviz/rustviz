#![allow(unused)]

fn first(v: Vec<String>) {
    println!("{v:?}") /* ; */
    ;
    // The print is over.
    let kept = v;
}

fn grouped(v: Vec<String>) {
    ; (
        (println!("{v:?}"))
    ) // )
    ;
    let kept = v /* ; */
    ;
    kept;
}

fn braced(s: String) {
    println! { "{s}" }
    let copy = s;
}

fn one(n: u8) { println!("{n}"); }

fn label(s: String) -> String {
    return (
        format!("{s}")
    ) /* ; */ ;
}
