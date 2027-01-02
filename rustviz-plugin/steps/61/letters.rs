#![allow(unused)]

struct Letter {
    name: String,
    note: String,
}

fn letters(mut p: Letter) {
    let r = &p.name;
    let n = p.note;
    let q = r;
}

fn every(mut p: Letter) {
    let a = p.note;
    let b = p.name;
}

fn none(mut p: Letter) {
    let x = p;
}

fn follows(mut p: Letter) {
    let r = &p.name;
    let n = p.note;
    let s = r;
    let t = p.name;
    let k = 0;
}

fn two(mut p: Letter) {
    let a = &p.name;
    let b = &p.name;
    let n = p.note;
    let c = a;
    let d = b;
}

fn replaced(mut p: Letter, other: Letter) {
    let a = p.note;
    p = other;
    let b = p.name;
}

fn hidden(mut p: Letter, other: Letter) {
    let n = p.note;
    {
        let p = other;
        let s = p.name;
    }
    let r = &p.name;
}

fn one_line(p: Letter) { let n = p.name; }
