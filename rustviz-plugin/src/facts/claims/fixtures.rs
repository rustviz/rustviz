//! Compiler inputs for the claim-layer tests. Compiled separately as a library.
#![feature(explicit_tail_calls)]
fn touch(_: i32) {}
fn correlation(c: bool, x: &String, y: &String) {
    let r = if c { x } else { y };
    if c {
        touch(1)
    } else {
        touch(2)
    }
    println!("{r}");
}
fn insert() {
    let mut x: Option<i32> = None;
    x.insert(match x {
        Some(v) => v,
        None => 0,
    });
    match x {
        Some(_) => touch(1),
        None => touch(0),
    }
}
fn nested(a: bool, b: bool) {
    if a {
        if b {
            touch(1)
        }
    }
}
fn carbon(f: fn() -> bool, g: fn() -> bool) {
    loop {
        if f() {
            touch(1)
        } else {
            touch(0)
        }
        if g() {
            break;
        }
    }
}
fn loops(f: fn() -> bool) {
    loop {
        loop {
            if f() {
                break;
            }
            touch(1)
        }
        touch(2);
        if f() {
            break;
        }
    }
}
fn stroke(a: bool, b: bool) {
    touch(0);
    if a {
        let _x = 1;
    }
    if b {
        return;
    }
    touch(2)
}
enum Color {
    Red,
    Green,
}
fn exhaustive(x: Color) {
    match x {
        Color::Red => touch(1),
        Color::Green => touch(2),
    }
}
fn guards(x: Option<i32>) {
    let Some(v) = x else {
        touch(0);
        return;
    };
    touch(v)
}
fn spin(f: fn() -> bool) {
    loop {
        if f() {
            touch(1);
            break;
        }
    }
}

fn phases() {
    let mut x = 1;
    x = 2;
}
fn complement(x: u8, s: String) {
    match x {
        0 => drop(s),
        1 => drop(s),
        _ => (),
    }
}
fn bypass(a: bool, b: bool, s: String) {
    if a {
        if b {
            drop(s);
        }
    } else {
        drop(s);
    }
}
fn early(mut x: i32, c: bool, kill: bool, leave: bool) {
    let y = x;
    loop {
        if kill {
            x = 2;
            break;
        }
        if leave {
            break;
        }
    }
    if c {
        let z = x;
    }
}
fn latch(f: fn() -> u8) {
    loop {
        match f() {
            0 => continue,
            1 => touch(1),
            _ => break,
        }
    }
}
fn forever() {
    loop {}
}
enum Void {}
enum Maybe {
    Empty,
    Dead(Void),
    Live,
}
fn imaginary(x: Maybe, y: Void) {
    match x {
        Maybe::Empty => touch(1),
        Maybe::Dead(_) => match y {},
        Maybe::Live => touch(2),
    }
}
fn uninhabited(x: Option<Void>, y: Void) {
    match x {
        Some(_) => match y {},
        None => touch(2),
    }
}
fn join(c: bool) -> i32 {
    let mut x = 1;
    if c {
        x = 2;
    } else {
        x = 3;
    }
    x
}
fn many(
    c0: bool,
    c1: bool,
    c2: bool,
    c3: bool,
    c4: bool,
    c5: bool,
    c6: bool,
    c7: bool,
    c8: bool,
    c9: bool,
    c10: bool,
    c11: bool,
    c12: bool,
    c13: bool,
    c14: bool,
    s: String,
) {
    if c0 {}
    if c1 {}
    if c2 {}
    if c3 {}
    if c4 {}
    if c5 {}
    if c6 {}
    if c7 {}
    if c8 {}
    if c9 {}
    if c10 {}
    if c11 {}
    if c12 {}
    if c13 {}
    if c14 {}
    drop(s);
}
// Keep the final switch mandatory. Calls in the preceding diamonds
// would allow an unwind before that decision.
fn diamonds(f: fn() -> bool, c: bool, bits: [bool; 15]) {
    let [a, b, d, e, g, h, i, j, k, l, m, n, o, p, q] = bits;
    if a {}
    if b {}
    if d {}
    if e {}
    if g {}
    if h {}
    if i {}
    if j {}
    if k {}
    if l {}
    if m {}
    if n {}
    if o {}
    if p {}
    if q {}
    if c {
        touch(1);
    }
    loop {
        if f() {
            break;
        }
    }
}
fn copied(c: bool) {
    let t = c;
    if c {
        touch(1)
    } else {
        touch(2)
    }
    if t {
        touch(3)
    } else {
        touch(4)
    }
}
fn excluded(c: u8) {
    if let 7 = c {
        touch(1)
    } else {
        touch(2)
    }
    if let 7 = c {
        touch(3)
    } else {
        touch(4)
    }
}
fn skip_arm(c: bool) -> i32 {
    let mut x = 1;
    if c {
        x = 2;
    }
    x
}
fn latch_name(a: bool, b: bool, c: bool, s: String) {
    while a {
        if b {
            drop(s);
            break;
        }
        if c {
            continue;
        }
        break;
    }
}
fn multi(f: fn() -> u8, h: fn() -> bool) {
    loop {
        match f() {
            0 => while h() {},
            1 => touch(1),
            _ => break,
        }
    }
}
fn returns() {
    return;
}
fn results(s: String, make: fn() -> String) {
    let t = make();
    drop(t);
    drop(s);
}
fn checker(c: bool, mut x: String, y: String) {
    let r = if c { &x } else { &y };
    println!("{r}");
}
fn fields(p: (u32, u32)) {
    let x = p.0;
    let y = p.1;
}
fn old(mut x: i32, c: bool, f: fn() -> i32, s: String) {
    if c {
        x = f()
    } else {
        x = f()
    };
    touch(x);
    drop(s)
}
fn reentry(c: fn() -> bool) {
    let mut x = 0;
    loop {
        x = 1;
        if c() {
            touch(x);
            break;
        }
        let r = &mut x;
        *r = 2;
    }
}
fn truncated(mut c: bool) {
    loop {
        if c {
            c = false;
        }
    }
}
fn leave() -> bool {
    true
}
fn resets() {
    let mut x;
    loop {
        let mut b = true;
        while b {
            b = false;
        }
        x = 1;
        if leave() {
            break;
        }
    }
}
enum Tags {
    A = 1,
    B = 7,
    C = 19,
}
fn tag_tests(e: Tags) -> i32 {
    if let Tags::A = e {
        return 1;
    }
    if let Tags::B = e {
        return 2;
    }
    if let Tags::C = e {
        return 3;
    }
    4
}
fn replaced(mut p: (i32, i32)) {
    touch(p.0);
    p.0 = 7;
    touch(p.0);
}
fn calls() {
    let s = String::from("a");
    touch(1);
    drop(s);
}

#[derive(Copy, Clone)]
enum CopiedTags {
    A,
    B,
    C,
}
fn excluded_copy(mut x: CopiedTags) -> i32 {
    let _p = &mut x;
    let e = x;
    if let CopiedTags::A = e {
        return 1;
    }
    if let CopiedTags::B = e {
        return 2;
    }
    if let CopiedTags::C = e {
        return 3;
    }
    4
}
// Isolate cycle reasoning from the possibility of an implicit panic.
fn counted(x: i32) {
    let _first = (x,);
    let mut i = 0_i32;
    while i < 3 {
        i ^= 3;
    }
    touch(x);
}
fn counted_checked(x: i32) {
    touch(x);
    let mut i = 0;
    while i < 3 {
        i += 1;
    }
    touch(x);
}
fn again(t: fn() -> bool, s: String) {
    loop {
        if t() {
            break;
        }
    }
    drop(s)
}
fn label_loop(t: fn() -> bool) {
    loop {
        touch(0);
        if t() {
            touch(1);
        } else {
            touch(2);
        }
        if t() {
            break;
        }
    }
}
#[cfg(target_arch = "x86_64")]
fn outputs(c: bool) -> i32 {
    let mut x = 1;
    let y: i32;
    if c {
        unsafe { std::arch::asm!("xor {0:e}, {0:e}", "xor {1:e}, {1:e}", out(reg) x, out(reg) y) }
    } else {
        x = 2;
        y = 0;
    }
    x + y
}
fn uniform(c: bool) -> i32 {
    let x = 1;
    if c {
        touch(1)
    } else {
        touch(2)
    }
    x
}

fn release(x: i32, c: bool) {
    let r = &x;
    if c {
        touch(*r)
    } else {
        touch(x)
    }
}
fn option_void(x: Option<Void>) -> i32 {
    if let Some(_) = x {
        999
    } else {
        0
    }
}
fn impossible(_: Void) {
    touch(1)
}
fn chars(x: char) -> i32 {
    match x {
        '\0'..='\u{d7ff}' => 0,
        '\u{e000}'..='\u{10ffff}' => 1,
        _ => 999,
    }
}
fn bools(x: bool) -> i32 {
    match x {
        true => 0,
        false => 1,
        _ => 999,
    }
}
fn after_for(n: u32) {
    touch(0);
    for _ in 0..n {}
    touch(9);
}
fn returns_normally(x: i32) {
    touch(x);
    forever();
    touch(x);
}
fn never() -> ! {
    loop {}
}
fn after_never() {
    never();
    touch(9)
}
fn bytes(x: u8) -> i32 {
    match x {
        0 | 2 | 4 | 6 | 8 | 10 | 12 | 14 | 16 | 18 | 20 | 22 | 24 | 26 | 28 | 30 | 32 | 34 | 36 | 38 | 40 | 42 | 44
        | 46 | 48 | 50 | 52 | 54 | 56 | 58 | 60 | 62 | 64 | 66 | 68 | 70 | 72 | 74 | 76 | 78 | 80 | 82 | 84 | 86
        | 88 | 90 | 92 | 94 | 96 | 98 | 100 | 102 | 104 | 106 | 108 | 110 | 112 | 114 | 116 | 118 | 120 | 122 | 124
        | 126 | 128 | 130 | 132 | 134 | 136 | 138 | 140 | 142 | 144 | 146 | 148 | 150 | 152 | 154 | 156 | 158 | 160
        | 162 | 164 | 166 | 168 | 170 | 172 | 174 | 176 | 178 | 180 | 182 | 184 | 186 | 188 | 190 | 192 | 194 | 196
        | 198 | 200 | 202 | 204 | 206 | 208 | 210 | 212 | 214 | 216 | 218 | 220 | 222 | 224 | 226 | 228 | 230 | 232
        | 234 | 236 | 238 | 240 | 242 | 244 | 246 | 248 | 250 | 252 | 254 => 0,
        1 | 3 | 5 | 7 | 9 | 11 | 13 | 15 | 17 | 19 | 21 | 23 | 25 | 27 | 29 | 31 | 33 | 35 | 37 | 39 | 41 | 43 | 45
        | 47 | 49 | 51 | 53 | 55 | 57 | 59 | 61 | 63 | 65 | 67 | 69 | 71 | 73 | 75 | 77 | 79 | 81 | 83 | 85 | 87
        | 89 | 91 | 93 | 95 | 97 | 99 | 101 | 103 | 105 | 107 | 109 | 111 | 113 | 115 | 117 | 119 | 121 | 123 | 125
        | 127 | 129 | 131 | 133 | 135 | 137 | 139 | 141 | 143 | 145 | 147 | 149 | 151 | 153 | 155 | 157 | 159 | 161
        | 163 | 165 | 167 | 169 | 171 | 173 | 175 | 177 | 179 | 181 | 183 | 185 | 187 | 189 | 191 | 193 | 195 | 197
        | 199 | 201 | 203 | 205 | 207 | 209 | 211 | 213 | 215 | 217 | 219 | 221 | 223 | 225 | 227 | 229 | 231 | 233
        | 235 | 237 | 239 | 241 | 243 | 245 | 247 | 249 | 251 | 253 | 255 => 1,
        _ => 999,
    }
}
fn signed_bytes(x: i8) -> i32 {
    match x {
        -128 | -126 | -124 | -122 | -120 | -118 | -116 | -114 | -112 | -110 | -108 | -106 | -104 | -102 | -100
        | -98 | -96 | -94 | -92 | -90 | -88 | -86 | -84 | -82 | -80 | -78 | -76 | -74 | -72 | -70 | -68 | -66 | -64
        | -62 | -60 | -58 | -56 | -54 | -52 | -50 | -48 | -46 | -44 | -42 | -40 | -38 | -36 | -34 | -32 | -30 | -28
        | -26 | -24 | -22 | -20 | -18 | -16 | -14 | -12 | -10 | -8 | -6 | -4 | -2 | 0 | 2 | 4 | 6 | 8 | 10 | 12
        | 14 | 16 | 18 | 20 | 22 | 24 | 26 | 28 | 30 | 32 | 34 | 36 | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54
        | 56 | 58 | 60 | 62 | 64 | 66 | 68 | 70 | 72 | 74 | 76 | 78 | 80 | 82 | 84 | 86 | 88 | 90 | 92 | 94 | 96
        | 98 | 100 | 102 | 104 | 106 | 108 | 110 | 112 | 114 | 116 | 118 | 120 | 122 | 124 | 126 => 0,
        -127 | -125 | -123 | -121 | -119 | -117 | -115 | -113 | -111 | -109 | -107 | -105 | -103 | -101 | -99 | -97
        | -95 | -93 | -91 | -89 | -87 | -85 | -83 | -81 | -79 | -77 | -75 | -73 | -71 | -69 | -67 | -65 | -63 | -61
        | -59 | -57 | -55 | -53 | -51 | -49 | -47 | -45 | -43 | -41 | -39 | -37 | -35 | -33 | -31 | -29 | -27 | -25
        | -23 | -21 | -19 | -17 | -15 | -13 | -11 | -9 | -7 | -5 | -3 | -1 | 1 | 3 | 5 | 7 | 9 | 11 | 13 | 15 | 17
        | 19 | 21 | 23 | 25 | 27 | 29 | 31 | 33 | 35 | 37 | 39 | 41 | 43 | 45 | 47 | 49 | 51 | 53 | 55 | 57 | 59
        | 61 | 63 | 65 | 67 | 69 | 71 | 73 | 75 | 77 | 79 | 81 | 83 | 85 | 87 | 89 | 91 | 93 | 95 | 97 | 99 | 101
        | 103 | 105 | 107 | 109 | 111 | 113 | 115 | 117 | 119 | 121 | 123 | 125 | 127 => 1,
        _ => 999,
    }
}
fn indirect(x: &Option<Void>) -> i32 {
    if let Some(_) = x {
        999
    } else {
        0
    }
}
fn no_result(make: fn() -> Void) {
    let _v = make();
    touch(9);
}
fn signed_ranges(x: i8) -> i32 {
    match x {
        -128..=-1 => 0,
        0..=127 => 1,
        _ => 999,
    }
}
fn partial_spin(x: i32, c: bool) {
    touch(x);
    if c {
        loop {}
    }
    touch(x)
}
fn done(_: bool, _: i32) {}
fn tail(c: bool, x: i32) {
    touch(x);
    if c {
        become done(c, 0)
    }
    touch(x)
}
fn stub() {
    touch(0);
    todo!()
}
fn main() {
    touch(0);
    std::process::exit(1)
}
fn assertion(c: bool) {
    touch(0);
    assert!(c);
    touch(9);
}
fn break_release(x: i32, c: bool) {
    let r = &x;
    loop {
        if c {
            break;
        }
        touch(*r);
    }
    touch(x);
}
fn sliced(c: bool) -> i32 {
    let x;
    if c {
        x = 1;
    } else {
        x = 2;
    }
    if c {
        loop {}
    }
    x
}
fn ref_byte(x: &u8) -> i32 {
    match *x {
        0 | 2 | 4 | 6 | 8 | 10 | 12 | 14 | 16 | 18 | 20 | 22 | 24 | 26 | 28 | 30 | 32 | 34 | 36 | 38 | 40 | 42 | 44
        | 46 | 48 | 50 | 52 | 54 | 56 | 58 | 60 | 62 | 64 | 66 | 68 | 70 | 72 | 74 | 76 | 78 | 80 | 82 | 84 | 86
        | 88 | 90 | 92 | 94 | 96 | 98 | 100 | 102 | 104 | 106 | 108 | 110 | 112 | 114 | 116 | 118 | 120 | 122 | 124
        | 126 | 128 | 130 | 132 | 134 | 136 | 138 | 140 | 142 | 144 | 146 | 148 | 150 | 152 | 154 | 156 | 158 | 160
        | 162 | 164 | 166 | 168 | 170 | 172 | 174 | 176 | 178 | 180 | 182 | 184 | 186 | 188 | 190 | 192 | 194 | 196
        | 198 | 200 | 202 | 204 | 206 | 208 | 210 | 212 | 214 | 216 | 218 | 220 | 222 | 224 | 226 | 228 | 230 | 232
        | 234 | 236 | 238 | 240 | 242 | 244 | 246 | 248 | 250 | 252 | 254 => 0,
        1 | 3 | 5 | 7 | 9 | 11 | 13 | 15 | 17 | 19 | 21 | 23 | 25 | 27 | 29 | 31 | 33 | 35 | 37 | 39 | 41 | 43 | 45
        | 47 | 49 | 51 | 53 | 55 | 57 | 59 | 61 | 63 | 65 | 67 | 69 | 71 | 73 | 75 | 77 | 79 | 81 | 83 | 85 | 87
        | 89 | 91 | 93 | 95 | 97 | 99 | 101 | 103 | 105 | 107 | 109 | 111 | 113 | 115 | 117 | 119 | 121 | 123 | 125
        | 127 | 129 | 131 | 133 | 135 | 137 | 139 | 141 | 143 | 145 | 147 | 149 | 151 | 153 | 155 | 157 | 159 | 161
        | 163 | 165 | 167 | 169 | 171 | 173 | 175 | 177 | 179 | 181 | 183 | 185 | 187 | 189 | 191 | 193 | 195 | 197
        | 199 | 201 | 203 | 205 | 207 | 209 | 211 | 213 | 215 | 217 | 219 | 221 | 223 | 225 | 227 | 229 | 231 | 233
        | 235 | 237 | 239 | 241 | 243 | 245 | 247 | 249 | 251 | 253 | 255 => 1,
        _ => 999,
    }
}
fn ref_signed(x: &i8) -> i32 {
    match *x {
        -128 | -126 | -124 | -122 | -120 | -118 | -116 | -114 | -112 | -110 | -108 | -106 | -104 | -102 | -100
        | -98 | -96 | -94 | -92 | -90 | -88 | -86 | -84 | -82 | -80 | -78 | -76 | -74 | -72 | -70 | -68 | -66 | -64
        | -62 | -60 | -58 | -56 | -54 | -52 | -50 | -48 | -46 | -44 | -42 | -40 | -38 | -36 | -34 | -32 | -30 | -28
        | -26 | -24 | -22 | -20 | -18 | -16 | -14 | -12 | -10 | -8 | -6 | -4 | -2 | 0 | 2 | 4 | 6 | 8 | 10 | 12
        | 14 | 16 | 18 | 20 | 22 | 24 | 26 | 28 | 30 | 32 | 34 | 36 | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54
        | 56 | 58 | 60 | 62 | 64 | 66 | 68 | 70 | 72 | 74 | 76 | 78 | 80 | 82 | 84 | 86 | 88 | 90 | 92 | 94 | 96
        | 98 | 100 | 102 | 104 | 106 | 108 | 110 | 112 | 114 | 116 | 118 | 120 | 122 | 124 | 126 => 0,
        -127 | -125 | -123 | -121 | -119 | -117 | -115 | -113 | -111 | -109 | -107 | -105 | -103 | -101 | -99 | -97
        | -95 | -93 | -91 | -89 | -87 | -85 | -83 | -81 | -79 | -77 | -75 | -73 | -71 | -69 | -67 | -65 | -63 | -61
        | -59 | -57 | -55 | -53 | -51 | -49 | -47 | -45 | -43 | -41 | -39 | -37 | -35 | -33 | -31 | -29 | -27 | -25
        | -23 | -21 | -19 | -17 | -15 | -13 | -11 | -9 | -7 | -5 | -3 | -1 | 1 | 3 | 5 | 7 | 9 | 11 | 13 | 15 | 17
        | 19 | 21 | 23 | 25 | 27 | 29 | 31 | 33 | 35 | 37 | 39 | 41 | 43 | 45 | 47 | 49 | 51 | 53 | 55 | 57 | 59
        | 61 | 63 | 65 | 67 | 69 | 71 | 73 | 75 | 77 | 79 | 81 | 83 | 85 | 87 | 89 | 91 | 93 | 95 | 97 | 99 | 101
        | 103 | 105 | 107 | 109 | 111 | 113 | 115 | 117 | 119 | 121 | 123 | 125 | 127 => 1,
        _ => 999,
    }
}
fn ref_char(x: &char) -> i32 {
    match *x {
        '\0'..='\u{d7ff}' => 0,
        '\u{e000}'..='\u{10ffff}' => 1,
        _ => 999,
    }
}
fn ref_bool(x: &bool) -> i32 {
    match *x {
        true => 0,
        false => 1,
        _ => 999,
    }
}
fn field_byte(x: (u8, i32)) -> i32 {
    match x.0 {
        0 | 2 | 4 | 6 | 8 | 10 | 12 | 14 | 16 | 18 | 20 | 22 | 24 | 26 | 28 | 30 | 32 | 34 | 36 | 38 | 40 | 42 | 44
        | 46 | 48 | 50 | 52 | 54 | 56 | 58 | 60 | 62 | 64 | 66 | 68 | 70 | 72 | 74 | 76 | 78 | 80 | 82 | 84 | 86
        | 88 | 90 | 92 | 94 | 96 | 98 | 100 | 102 | 104 | 106 | 108 | 110 | 112 | 114 | 116 | 118 | 120 | 122 | 124
        | 126 | 128 | 130 | 132 | 134 | 136 | 138 | 140 | 142 | 144 | 146 | 148 | 150 | 152 | 154 | 156 | 158 | 160
        | 162 | 164 | 166 | 168 | 170 | 172 | 174 | 176 | 178 | 180 | 182 | 184 | 186 | 188 | 190 | 192 | 194 | 196
        | 198 | 200 | 202 | 204 | 206 | 208 | 210 | 212 | 214 | 216 | 218 | 220 | 222 | 224 | 226 | 228 | 230 | 232
        | 234 | 236 | 238 | 240 | 242 | 244 | 246 | 248 | 250 | 252 | 254 => 0,
        1 | 3 | 5 | 7 | 9 | 11 | 13 | 15 | 17 | 19 | 21 | 23 | 25 | 27 | 29 | 31 | 33 | 35 | 37 | 39 | 41 | 43 | 45
        | 47 | 49 | 51 | 53 | 55 | 57 | 59 | 61 | 63 | 65 | 67 | 69 | 71 | 73 | 75 | 77 | 79 | 81 | 83 | 85 | 87
        | 89 | 91 | 93 | 95 | 97 | 99 | 101 | 103 | 105 | 107 | 109 | 111 | 113 | 115 | 117 | 119 | 121 | 123 | 125
        | 127 | 129 | 131 | 133 | 135 | 137 | 139 | 141 | 143 | 145 | 147 | 149 | 151 | 153 | 155 | 157 | 159 | 161
        | 163 | 165 | 167 | 169 | 171 | 173 | 175 | 177 | 179 | 181 | 183 | 185 | 187 | 189 | 191 | 193 | 195 | 197
        | 199 | 201 | 203 | 205 | 207 | 209 | 211 | 213 | 215 | 217 | 219 | 221 | 223 | 225 | 227 | 229 | 231 | 233
        | 235 | 237 | 239 | 241 | 243 | 245 | 247 | 249 | 251 | 253 | 255 => 1,
        _ => 999,
    }
}
fn exposed(mut x: i8) -> i32 {
    let _p = &mut x;
    match x {
        -128..=-1 => 0,
        0..=127 => 1,
        _ => 999,
    }
}

fn takes(s: String) {
    touch(s.len() as i32);
}
fn after_join(c: bool, s: String) {
    if c {
        touch(1);
    } else {
        touch(2);
    }
    touch(s.len() as i32);
}

fn no_value(_: bool, _: bool, _: i32) -> Void { loop {} }
fn tail_void(c: bool, d: bool, x: i32) -> Void {
    touch(x);
    if c { become no_value(c, d, 0) }
    touch(x);
    std::process::exit(2)
}

fn multi_format(h: &i32, b: &i32) {
    println!("{} {}", h, b);
}
fn compare_ints() {
    let n = 3;
    if n > 5 {
        touch(1);
    }
    let neg = -6i16;
    if -4i16 <= neg {
        touch(2);
    }
    let wide = 65537u64;
    if wide == 1 {
        touch(3);
    }
}
fn assertion_args(a: &i32, b: &i32) {
    touch(*a);
    assert_eq!(a, b);
}
fn mixed_exit(c: bool, x: i32) {
    touch(x);
    if c {
        touch(x);
        std::process::exit(3);
    }
}

fn checked_index(i: usize) {
    let _value = [0][i];
    loop {}
}
fn safe_index() {
    let _value = [0][0];
    loop {}
}
