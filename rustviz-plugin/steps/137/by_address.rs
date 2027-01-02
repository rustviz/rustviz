#![allow(unused)]

struct Window {
    inner: Option<String>,
    line: String,
}

enum Part {
    Open(String, i32),
    Shut(String),
    Other,
}

fn see(s: &String) {}
fn change(s: &mut String) {}
fn inspect(x: &Option<String>) {}
fn set(x: &mut Option<String>) {}
fn take(i: i32) {}
fn pair(i: i32, j: i32) {}

fn name(name: Option<String>) {
    if let Some(n) = &name {
        see(n);
    }
    inspect(&name);
}

fn conditional(mut o: Option<String>) {
    if let Some(s) = &mut o {
        change(s);
    } else {
        o = None;
    }
    set(&mut o);
}

fn unused(mut o: Option<String>) {
    if let Some(_) = &mut o {
        o = None;
    }
}

fn split(mut o: Option<String>, mut other: String) {
    let t = match &mut o {
        Some(s) => s,
        None => &mut other,
    };
    change(t);
    set(&mut o);
}

fn nested(mut x: Option<String>, mut y: Option<String>, mut spare: String) {
    let p = &mut x;
    let q = &mut y;
    let s = match &mut *p {
        Some(a) => a,
        None => match &mut *q {
            Some(b) => b,
            None => &mut spare,
        },
    };
    change(s);
    set(p);
    set(q);
}

fn sibling(mut x: Window) {
    let old = &x.line;
    match &mut x.inner {
        Some(t) => change(t),
        _ => (),
    }
    see(old);
    inspect(&x.inner);
}

fn behind(x: &mut Window) {
    if let Some(t) = &mut x.inner {
        change(t);
    }
    see(&x.line);
}

fn independent(mut x: Option<String>, mut y: Option<String>) {
    let mut p = &mut x;
    if let Some(t) = &mut *p {
        p = &mut y;
        t.push('x');
        set(p);
    }
}

fn fallbacks(mut x: Option<String>, mut y: Option<String>) {
    if let Some(a) = &mut x {
        change(a);
    } else if let Some(b) = &mut y {
        if let Some(c) = &mut x {
            change(c)
        }
        change(b);
    }
    set(&mut y);
}

fn several(mut x: Part) {
    match &mut x {
        Part::Open(s, n) => {
            s.clear();
            *n = 4;
        }
        Part::Shut(t) => t.push('!'),
        Part::Other => (),
    }
}

fn together(a: Option<i32>, mut b: Option<i32>) {
    pair(
        match &a {
            Some(n) => *n,
            None => 1,
        },
        match &mut b {
            Some(m) => *m,
            None => 2,
        },
    );
}

fn whole(o: Option<i32>) {
    if let t @ Some(n) = &o {
        take(*n);
        let _s = t;
    }
}

fn explicit(o: Option<i32>) -> i32 {
    match &o {
        &Some(n) => n,
        &None => 7,
    }
}

fn tail(a: Option<i32>, c: bool) -> i32 {
    if c {
        match &a {
            Some(n) => *n,
            _ => 0,
        }
    } else {
        1
    }
}

fn scalar(i: i32, c: bool) {
    match &i {
        0 => (),
        x => take(*x),
    }
    if let true = &c {}
}

fn multiline(mut o: Option<String>) {
    if let Some(
        t
    ) =
    (
        /* & */ & /* first */ mut
        (
            o
        )
    )
    {
        t.push('!');
    } else {
        o = None;
    }
    inspect(&o);
}

fn main() {}
