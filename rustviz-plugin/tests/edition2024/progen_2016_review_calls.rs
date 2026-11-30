fn take<T>(_value: T, _arg: u32) {}

fn other() -> u32 { 0 }

fn nested_arg(mut choice: Option<String>) {
    if let Some(x) = &mut choice {
        take(x, other());
    }
    drop(choice);
}

fn sibling_arms(mut choice: Option<String>, test: bool) {
    if let Some(x) = &mut choice {
        if test {
            take(x, 1);
        } else {
            take(x, 2);
        }
    }
    drop(choice);
}

fn reference_slot<'a>(mut o: [Option<&'a String>; 1], replacement: &'a String) {
    if let Some(x) = &mut o[0] {
        *x = replacement;
        take(x, 0);
    }
    drop(o);
}
