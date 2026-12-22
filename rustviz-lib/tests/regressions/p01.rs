//! Programs 1 to 80 of the old tests' list.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    Program { id: "known_bugs/1123_self_reslice", lines: &[Usable("s", 1, 2)], ..PROGRAM },
];
