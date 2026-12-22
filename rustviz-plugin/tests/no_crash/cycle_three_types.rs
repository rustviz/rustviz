// The cycle goes through three types, by mutable reference (#2023).
struct A { b: Option<Box<B>> }
struct B { c: Option<Box<C>> }
struct C { a: Option<Box<A>> }

fn walk(first: &mut Option<Box<A>>) {
    let mut cur = first;
    while let Some(a) = cur.as_mut() {
        let Some(b) = a.b.as_mut() else { return };
        let Some(c) = b.c.as_mut() else { return };
        cur = &mut c.a;
    }
}
