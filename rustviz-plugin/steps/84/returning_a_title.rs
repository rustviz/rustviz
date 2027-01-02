#![allow(unused)]

fn same(p: &mut String) -> &mut String {
    p
}

fn view(p: &String) -> &str {
    &p[..1]
}

fn first(p: &mut String) -> &str {
    p.push('.');
    &p[..1]
}

fn choose<'a>(longer: bool, p: &'a mut String, q: &'a mut String) -> &'a mut String {
    if longer { p } else { q }
}

fn unchanged(p: &mut String) -> &mut String {
    p.push('!');
    p
}

fn by_hand(p: &mut String) -> &mut String {
    p.clear();
    &mut *p
}

fn one_call(p: &mut String) -> &mut String {
    same(p)
}

fn after_push(p: &mut String) -> &mut String {
    p.push('.');
    same(p)
}

fn through_address(p: &mut String) -> &mut String {
    same(&mut *p)
}

fn branch(c: bool, p: &mut String) -> &mut String {
    if c { same(p) } else { p }
}

fn branch_inside(c: bool, p: &mut String) -> &mut String {
    if c {
        p.push('!');
        same(p)
    } else {
        p
    }
}

fn last(c: bool, p: &mut String) -> &mut String {
    if c && p.is_empty() {
        p.push('!');
    }
    same(p)
}

fn view_after_push(p: &mut String) -> &str {
    p.push('.');
    view(p)
}

fn shared_after_push(p: &mut String) -> &String {
    p.push('.');
    &*p
}

fn read(p: &mut String) -> &String {
    p
}

fn slice_call(p: &mut String) -> &str {
    first(p)
}

fn slice_again(p: &mut String) -> &str {
    first(&mut *p)
}

fn borrow_twice(p: &mut String) -> &mut String {
    same(same(p))
}

fn see_twice(p: &mut String) -> &str {
    view(same(p))
}

fn two_arguments<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a mut String {
    choose(c, p, q)
}

fn after_a_number(p: &mut String) -> &str {
    let n = p.len();
    &p[..n]
}

fn view_on_one_side(p: &mut String, c: bool) -> &str {
    if c { view(p) } else { &p[..1] }
}

fn local_text(p: &mut String) -> &str {
    let mut title = String::from("before");
    title.push('!');
    p.push_str(&title);
    &p[..1]
}

fn result_in_list(p: &mut String) -> &str {
    let titles = vec!["book", "ticket"];
    println!("{titles:?}");
    first(p)
}

fn main() {
    let mut title = String::from("Book");
    one_call(&mut title).push('!');
    println!("{}", first(&mut title));
}
