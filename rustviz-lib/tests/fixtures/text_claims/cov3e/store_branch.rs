struct Member {
    name: String,
}
fn main() {
    let mut v = vec![
        Member {
            name: String::from("first"),
        },
        Member {
            name: String::from("old"),
        },
    ];
    if v.len() > 1 {
        v.last_mut().unwrap().name = String::from("yes");
    } else {
        v[0].name = String::from("no");
    }
    assert_eq!(v[0].name, "first");
    assert_eq!(v[1].name, "yes");
}
