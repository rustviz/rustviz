fn first(a: &mut i32, _: i32) -> &i32 {
    a
}
fn pair(x: Option<String>, y: Option<String>, order: &mut Vec<u8>) -> Option<()> {
    let left = Box::new(x);
    let right = Box::new(y);
    drop(((*left)?, {
        order.push(1);
        (*right)?
    }));
    order.push(2);
    Some(())
}
fn main() {
    let mut v = Vec::new();
    let mut n = 2;
    v.push(first(&mut n, 1));
    assert_eq!(v[0], &2);
    let mut order = Vec::new();
    assert!(pair(None, None, &mut order).is_none());
    assert!(order.is_empty());
    assert!(pair(Some(String::new()), None, &mut order).is_none());
    assert_eq!(order, [1]);
    assert!(pair(Some(String::new()), Some(String::new()), &mut order).is_some());
    assert_eq!(order, [1, 1, 2]);
}
