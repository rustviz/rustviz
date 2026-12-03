// V2: standard slice iterator advancement preserves the collection origin.
// A user-defined iterator or Deref has no such summary.
fn local_view(xs: &[i32]) -> &i32 { &xs[1] }
fn main() {
    let values = vec![3, 5, 7];
    let mut iter = values.iter();
    let first = iter.next().unwrap();
    let second = iter.next().unwrap();
    assert!(std::ptr::eq(first, &values[0]));
    assert!(std::ptr::eq(second, &values[1]));
    let middle = local_view(&values);
    assert!(std::ptr::eq(middle, &values[1]));
    let mut a = 11;
    let mut option = Some(&mut a);
    if let Some(taken) = option.take() {
        *taken += 1;
    }
    assert_eq!(a, 12);
    let mut owned = Some(23);
    if let Some(slot) = owned.as_mut() {
        *slot += 1;
    }
    assert_eq!(owned, Some(24));
    let last = forwarded(&mut iter).unwrap();
    assert!(std::ptr::eq(last, &values[2]));
    let mut other_iter = values.iter();
    let again = borrowed_loop(&mut other_iter).unwrap();
    assert!(std::ptr::eq(again, &values[0]));
    println!("iterator continuation, local view, take, as_mut: ok");
}

// The standard forwarding impl for &mut I does not make the iterator
// object itself the lender of an element. Its origin is unknown in this body.
fn forwarded<'a>(mut iterator: &mut std::slice::Iter<'a, i32>) -> Option<&'a i32> {
    if let Some(forwarded_item) = <&mut std::slice::Iter<'a, i32> as Iterator>::next(&mut iterator) {
        return Some(forwarded_item);
    }
    None
}

fn borrowed_loop<'a>(iterator: &mut std::slice::Iter<'a, i32>) -> Option<&'a i32> {
    for forwarded_loop_item in iterator {
        return Some(forwarded_loop_item);
    }
    None
}
