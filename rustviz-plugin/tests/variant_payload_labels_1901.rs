enum Payload {
    Named { pair: (i32, i32) },
    Many(i32, i32, i32, i32, i32, i32),
}

fn tuple_fields(input: &mut Payload) {
    let Payload::Many(ref mut first, ref mut second, ..) = *input else { return };
    std::hint::black_box(());
    std::hint::black_box((first, second));
}

fn named_field(input: &mut Payload) {
    let Payload::Named { ref mut pair } = *input else { return };
    std::hint::black_box(());
    std::hint::black_box(pair);
}

fn part_of_field(input: &mut Payload) {
    let Payload::Named { pair: (ref mut left, _) } = *input else { return };
    std::hint::black_box(());
    std::hint::black_box(left);
}

fn owned_variant() {
    let owner = Some(42);
    let Some(ref value) = owner else { return };
    let callback = move || value;
    let result = keep_shared(&callback);
    std::hint::black_box(result);
}

fn keep_shared<'a>(f: impl FnOnce() -> &'a i32) -> Option<&'a i32> {
    Some(f())
}

fn middle_tuple_fields(input: &mut Payload) {
    let Payload::Many(_, _, ref mut third, ref mut fourth, ..) = *input else { return };
    std::hint::black_box(());
    std::hint::black_box((third, fourth));
}

fn last_tuple_fields(input: &mut Payload) {
    let Payload::Many(.., ref mut fifth, ref mut sixth) = *input else { return };
    std::hint::black_box(());
    std::hint::black_box((fifth, sixth));
}

fn separate_tuple_loans(input: &mut Payload) {
    let Payload::Many(ref mut first, ref mut second, ..) = *input else { return };
    std::hint::black_box(first);
    std::hint::black_box(());
    std::hint::black_box(second);
}

fn nested_reference(input: &mut &mut Option<i32>) {
    let Some(ref mut number) = **input else { return };
    std::hint::black_box(());
    std::hint::black_box(number);
}

fn reference_payload(input: &mut Option<&mut String>) {
    let Some(&mut ref text) = *input else { return };
    std::hint::black_box(());
    std::hint::black_box(text);
}

fn reference_payload_part(input: &mut Option<&mut (i32, i32)>) {
    let Some(&mut (ref first, _)) = *input else { return };
    std::hint::black_box(());
    std::hint::black_box(first);
}

fn maybe_keep<'a>(flag: bool, f: impl FnOnce() -> &'a i32) -> Option<&'a i32> {
    if flag { Some(f()) } else { None }
}

fn conditional_release(flag: bool, option: &mut Option<i32>) {
    let Some(ref value) = *option else { return };
    let callback = move || value;
    let result = maybe_keep(flag, &callback);
    std::hint::black_box(result);
    std::hint::black_box(&mut *option);
}

fn tuple_container(input: &mut (Option<i32>, i32)) {
    let Some(ref mut number) = input.0 else { return };
    std::hint::black_box(());
    std::hint::black_box(number);
}
