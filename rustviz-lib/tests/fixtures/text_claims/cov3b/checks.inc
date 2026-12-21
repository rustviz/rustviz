// Each program executes both branch outcomes and checks the origins
// used by the synthetic records in common/text_claims/pins.rs.
fn missing() {}
fn restored() {}
fn seen() {}
fn consume(n: &u32) {
    assert_eq!(*n, 7);
}

fn unconditional(mut item: String) -> String {
    item = "new".to_owned();
    item
}

fn conditional(mut item: String, take: bool) -> String {
    if take {
        drop(item);
    }
    item = "new".to_owned();
    item
}

fn relation(owner: u32) {
    let r = &owner;
    consume(r);
}

fn format_pair(left: u32, right: u32) -> String {
    format!("{left} and {right}")
}

fn loan(owner: u32) {
    let hold = ((&owner,),);
    consume(hold.0 .0);
    consume(&owner);
}

fn staged(flag: bool, input: String) -> String {
    let a = if flag { 1 } else { 2 };
    let saved = input;
    let get = move || saved;
    assert_eq!(a, if flag { 1 } else { 2 });
    get()
}

fn release(pair: (u32, u32)) {
    consume(&pair.0);
}

fn adjusted(mut list: Vec<u32>) {
    assert_eq!(list.first(), Some(&7));
    *list.first_mut().unwrap() = 8;
    assert_eq!(list[0], 8);
}

fn results(data: String, other: String) {
    let size = data.len();
    assert_eq!(size, 1);
    assert_eq!(other.len(), 2);
}

fn transfer(value: String) {
    drop(value);
}

fn main() {
    transfer("end".into());
    results("x".to_owned(), "yz".to_owned());
    adjusted(vec![7]);
    release((7, 9));
    assert_eq!(format_pair(7, 9), "7 and 9");
    loan(7);
    for flag in [false, true] {
        assert_eq!(staged(flag, "abc".into()), "abc");
        partial(flag);
        references(flag);
        assert_eq!(unconditional("a".to_owned()), "new");
        assert_eq!(conditional("b".to_owned(), flag), "new");
        relation(7);
    }
}
