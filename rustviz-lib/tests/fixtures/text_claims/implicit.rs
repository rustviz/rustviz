// On c the second use of s precedes an exit with no normal return.
// Only a successful checked operation can enter the infinite loop.
fn bound(c: bool, i: usize, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        let a = [0];
        println!("{}", a[i]);
        loop {}
    }
    m.push('a');
}

fn overflow(c: bool, i: usize, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        println!("{}", i + 1);
        loop {}
    }
    m.push('a');
}

fn divide(c: bool, i: usize, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        println!("{}", 1 / i);
        loop {}
    }
    m.push('a');
}

fn impossible() -> std::convert::Infallible { panic!() }

fn uninhabited(c: bool, i: usize, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        impossible();
    }
    m.push('a');
}

fn no_return(c: bool, i: usize, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        unsafe { std::arch::asm!("", options(noreturn)) }
    }
    m.push('a');
}
