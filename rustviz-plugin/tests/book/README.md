# Rust Book examples

These programs are short examples in the style of *The Rust Programming
Language*. The [Book suite](../../../rustviz-lib/tests/book.rs) discovers
all the Rust files here. Each must give a page that passes the
[shared checks](../README.md). For example, in
[c4_05_gives_ownership](c4_05_gives_ownership.rs) both the function returning
a String and `main` get timelines. In
[unwrap_or](c6_09_option_unwrap_or.rs) `main` passes a copy of its
option. In [expect](c9_03_expect_string.rs) the whole option moves.
In [can_hold](c5_09_can_hold.rs) the two rectangles are borrowed by
the method. In [the vector example](c8_06_vec_push_string.rs)
`len` borrows the vector. Each print call borrows the method's result.

In [the first User example](c5_01_struct_field_read.rs), the four
arrows name four fields of one variable. In
[build_user](c5_03_build_user_shorthand.rs), follow the two Strings
into the struct and find the same fields on the print in `main`.

The historical table assessed wider features, including references and
control flow. Its expected wording and records of incorrect text belonged
to that implementation. The examples remain as inputs. A notice is
evidence only that the feature is outside the lesson.

With the matching plugin installed, inspect one chapter with

```sh
RV_BOOK_ONLY=c4_ RV_BOOK_DUMP=target/book-tips cargo test --locked -p rustviz-lib --test book -- --nocapture
```

The dump includes plain notices and hover text in visible line order.
Use `RV_BOOK_JOBS` to limit simultaneous renders.
