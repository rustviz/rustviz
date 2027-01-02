#![allow(unused)]

fn show(n: i32) {}

fn braces(a: String, c: bool) {
    let r = &a;
    if c /* { */
    {
        show(1);
    } else {
        println!("{r}");
    }
}

fn after_else(a: String, c: bool, d: bool) {
    let r = &a;
    if c {
        println!("{r}");
    } else // if
    if d {
        show(2);
    }
}

fn skipped(a: String, n: i32) {
    let r = &a;
    if (
        n != 0
    )
    /* stray { */
    {
        println!("{r}");
    }
}

fn patterns(a: String, n: i32) {
    let r = &a;
    match n {
        (0)
            => /* => */
            show(0),
        1 =>
        {
            show(1);
        }
        _ => println!("{r}"),
    }
}

fn some(a: String, v: Option<String>) {
    let r = &a;
    if let (None) =
        v
    {
        show(0);
    } else {
        println!("{r}");
    }
}

fn no_value(a: String, v: Option<String>) {
    let r = &a;
    if let None = v {
        println!("{r}");
    } else /* } */
    {
    }
}

fn compact(a: String, c: bool) {
    let r = &a;
    if c { println!("{r}"); } else {}
}

fn grouped(a: String, mut n: i32) {
    let p = &mut n;
    *p = 1;
    let r = &a;
    if let ((1)) =
        n
    {
        show(1);
    } else {
        println!("{r}");
    }
}
