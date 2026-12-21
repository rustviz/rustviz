// W2: the caller supplies the referent; a stored reference is not a
// borrow of its destination slot. MIR and runtime/conflicting-use
// witnesses are preserved in cx-rv3-w2.artifacts/evidence.
struct Fields<'a> { reference: &'a i32, count: i32 }

fn replace<'a>(parent: &mut Fields<'a>, incoming: Fields<'a>) {
    *parent = incoming;
}

fn field(value: &mut Fields<'_>) {
    let count = &mut value.count;
    *count += 1;
}

fn bind_and_write(value: &mut i32) {
    let local = &mut *value; *local += 1;
}

fn main() {
    let first = 1;
    let second = 2;
    let mut holder = Fields { reference: &first, count: 0 };
    replace(&mut holder, Fields { reference: &second, count: 7 });
    field(&mut holder);
    bind_and_write(&mut holder.count);
    assert!(std::ptr::eq(holder.reference, &second));
    assert_eq!(holder.count, 9);
}

fn moved_parameter(input: &mut i32) {
    let moved = input;
    *moved += 1;
}

fn nested_slot_repoint<'a>(slot: &mut &'a mut i32, next: &'a mut i32) {
    let kept = &mut **slot;
    *slot = next;
    *kept += 1;
}
