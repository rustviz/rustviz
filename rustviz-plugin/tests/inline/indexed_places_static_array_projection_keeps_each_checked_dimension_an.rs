#![allow(static_mut_refs)]
        static TABLE: [[i32; 3]; 2] = [[1,2,3],[4,5,6]];
        static mut GRID: [[i32; 3]; 2] = [[1,2,3],[4,5,6]];
        pub fn element() -> &'static i32 { &TABLE[0][1] }
        pub unsafe fn distinct() -> &'static mut i32 { unsafe { &mut GRID[1][2] } }
