struct Pair { a: Option<String>, b: String }
fn field(mut p: Pair, replacement: Option<String>, flag: bool) {
    drop(p.b);
    let Some(first) = p.a else {
        if flag { p.a = replacement; }
        return;
    };
    drop(first);
}

fn capture(mut u: Option<String>, fresh: Option<String>, flag: bool) {
    let once = || {
        let Some(t) = u else {
            if flag { u = fresh; }
            return;
        };
        drop(t);
    };
    once();
}

fn two_parts(mut u: Option<(String, String)>, replacement: Option<(String, String)>, flag: bool) {
    let once = || {
        let Some((s, t)) = u else {
            if flag { u = replacement; }
            return;
        };
        drop((s, t));
    };
    once();
}

fn separate(mut item: Option<String>, text: String, flag: bool) {
    let once = || {
        drop(text);
        let Some(name) = item else {
            if flag {
                item = if flag { Some(String::new()) } else { None };
            }
            return;
        };
        drop(name);
    };
    once();
}

fn nested(mut u: Option<Option<String>>, fresh: Option<Option<String>>, flag: bool) {
    let once = || {
        let Some(Some(first)) = u else {
            if flag { u = fresh; }
            return;
        };
        drop(first);
    };
    once();
}

enum E { First(String, String), Second(String), Other }
fn variants(mut u: E, fresh: E, flag: bool) {
    let once = || {
        let E::First(one, _) = u else {
            if flag { u = fresh; }
            return;
        };
        drop(one);
    };
    once();
}

fn restored(mut item: Option<String>, fresh: Option<String>) {
    let once = || {
        if let Some(name) = item {
            drop(name);
            item = fresh;
        }
    };
    once();
}

fn selected(mut item: E, fresh: E, flag: bool) {
    let E::First(name, _) = item else {
        if flag { item = fresh; }
        return;
    };
    drop(name);
}

fn mixed(mut item: Option<E>, fresh: Option<E>, flag: bool) {
    let Some(E::First(name, _)) = item else {
        item = fresh;
        return;
    };
    drop(name);
    if flag { item = fresh; }
}

fn guarded(mut item: Result<E, String>, fresh: Result<E, String>, flag: bool) {
    match item {
        Ok(E::First(name, _)) if flag => drop(name),
        _ => item = fresh,
    }
}

fn main() {}
