# S and R · From the student's program to the student's page

Consider a student who has changed only the name of one parameter.
The new code is on the left. An entirely correct drawing of the
previous edition on the right would be a false explanation. There
are two equalities to prove outside [the history](2-values.md) and
[the drawing](delivery-proof.md).

Fix one configuration of the pinned compiler, including edition,
crate type, target, features, profile, lint levels and dependencies.
Write `S₀` for the source chosen at the host and `N` for rustc's
source normalization, including initial BOM removal and CRLF folding.
Let `P` consist of the audited pair of SVGs, height, decisions and
notices. The public view of P consists of the panels and the notices.
The decisions also travel to the library. Author diagnostics have a
separate recipient.

**S (source).** On publication the selected compiler text is
`N(S₀)`, in the configuration selected below. A drawn insertion
denotes a single editable occurrence in that compilation. The visible
listing preserves every source row and its number under the
[directive rule](15-excerpts.md). Every judgment concerns the
unabridged program, including functions with no drawing.

**R (arrival).** For a current successful request the reader gets
the public view of that same P. Taking away host decorations recovers
the two audited panels and the ordered text of every notice. A
refusal, transport failure or failed validation cannot be substituted
for either member of the pair. The host reports failure or, if the
reader has already changed the request, retires the obsolete answer.

The intervening obligations have other proofs. A relates the
[instruction reading](3-instructions.md) to the compiler. B concerns
one inserted use, C the [holders of a loan](10-shared.md). D1 gives
the constructors and D2 the independent checks of each statement.
E counts every obligation up to explicit exemptions. F recovers that
account from the actual marks, including their links. S supplies
their input and R transports their conclusion.

## S · Which text and which check?

| Entry | Definition of S₀ | First consumer |
| --- | --- | --- |
| `cargo rv-plugin` | The selected source of the requested Cargo check | rustc's file loader |
| `rustviz html` or `rustviz svg` | The UTF-8 contents of the named file | [CLI](../../rustviz-cli/src/lib.rs) |
| mdBook | One complete Markdown code block with the configured tag | [preprocessor](../../mdbook-rustviz/src/preprocessor.rs) |
| Playground | The editor document at Generate, including automatic generation | [editor](../../playground/frontend/src/App.tsx) |

For Markdown the input is the text **after Markdown parsing** of
the chapter received by the preprocessor. Quote prefixes and fence
indentation belong to Markdown. A text event can be just part of a
block. Consume Start, concatenate *all* text fragments through the
matching End, or fail the transformation. The empty concatenation
also denotes a program. Use the complete string for compilation.
A playground link needs at least one byte. Emit none for an empty
fence, since `#code=` opens the default example. For every nonempty
string, even a single space, the UTF-8 encoding in the optional link
is reversible. Book source lines in build diagnostics count from
the opening fence.

In the editor LF is the separator. Import and
[link decoding](../../playground/frontend/src/linkCode.ts) require
valid UTF-8. A selection sets the document before reading it back.
The menu can ignore end spaces when choosing a label. Only the
document string supplies the cache lookup and the JSON request.
Trimming a single space after a backslash inside a string could
otherwise turn a syntax error into an accepted continuation. The
[service](../../playground/src/main.rs) checks the request size and
passes the decoded string to the library. An oversized request gets
a refusal. Neither a byte prefix nor a reconstruction from the menu
name is a candidate.

All three snippet hosts use [the same library](../../rustviz-lib/src/lib.rs).
The local writer and the [runner](../../playground/runner/rv-runner.sh)
create a new package with its own workspace and target area, the
pinned toolchain, edition 2024 and one source file. The local route
writes the string. The runner reads its stream through EOF into that
file. A successful producer requires a successful complete write.
Every request gets a fresh directory even if the parent is reused.
No previous module or Cargo artifact can complete this example.

**Entry lemma.** A filename is insufficient evidence of crate type.
For a snippet the [driver](../src/lib.rs) asks rustc to expand and
resolve as an executable first. A root function for `main` is
determined by resolution, hence takes account of `cfg`, raw names,
renamings and expansion. Continue this very compilation when there
is an entry or the explicit executable entry conventions apply.
Only in the absence of an entry does the callback stop before
analysis and select a fresh library compilation. In particular an
incorrect parameter list or return type cannot trigger a retry. No
preliminary expansion produces a page. The library case explains why
a file containing only a helper works. The program case both
requires the entry signature and regards `main` as used.

An actual Cargo target retains its declared kind and edition,
including a library that exports a function named `main`. Preserve
the project's lint levels, including command-line denials supplied
by Cargo. The compiler options added by the driver request source
coverage and unoptimized MIR. Region identities for the loan check
come from the compiler objects. Revealing their internal numbers
or tracking diagnostic construction sites in student messages
is unnecessary.

**Which bodies receive the late MIR checks?** On this pin a metadata
check can finish without drop elaboration on ordinary functions.
RustViz needs a private elaboration for the drop proof. The same
pass sequence diagnoses known panics. Running it only for a drawing
would make the verdict on `1/0` depend on whether the lesson covers
the containing function.

Use the compiler's own set of bodies for this phase of a build
(`rustc_interface/src/passes.rs` at `MIR_borrow_checking`). The
[query hook](../src/steps/facts.rs) requests
`mir_drops_elaborated_and_const_checked` on every nontrivial body
when a metadata check would not require it on all of them.
Perform this before the compiler assesses lint expectations so
that an expected lint also counts in an omitted body. The usual
lint levels still apply. An error precludes publication. This is
a stronger check than ordinary `cargo check` for these diagnostics.
It makes no assertion about code generation, instantiating generic
code, later constant evaluation, linking or running the program.

The [edit experiment](../../rustviz-lib/tests/common/rustc.rs) uses
an independent choice on ordinary entry examples. It first asks the
pin to check an executable and retries as a library on E0601. It
never retries an ill-typed entry as a library merely because it failed.

**Occurrence lemma.** Suppose a proposed edit at one displayed token
could affect two copies of a function. Equal byte offsets in one
listing would not show which copy constrained the answer. Identify
the input at the [loader](../src/steps/inputs.rs) before source map
interning. Register each request before passing control to the
loader. Text and binary reads pass through the same operation.
A request has a position independent of its path, so neither a
repeated path nor a change in completion order loses a read.
Every position must have an answer. A failed open contributes
nothing, a successful open contributes one identity. Before
sending an answer, traverse the request paths again, obtaining
each successful file's identity anew and consuming the list used
for admission in order. Require both sequences to end together.
Thus omitting a reply, changing a successful identity or counting
a repeated read just once cannot justify publication.

There is a trust boundary here. We assume rustc makes the relevant
reads via the installed loader, both entry points route them to
this observer, and the observer faithfully registers the requested
path and success or failure. There is no independent way to recover
all invocations from the interned source map. On Unix identity is
the device and inode, on
Windows the volume and file index. Elsewhere use canonical paths
with the premise that distinct canonical paths do not name the
same file. A hard link is therefore detected on Unix. Distinct
source map intervals for that identity must have equal normalized
contents. [Selection](../src/steps/file.rs) translates every one of
their starts. A second read, a second interval or a repeated written
heading suffices to withhold drawings for that input. A binary
inclusion can matter even when there is no second function. Editing
the file can change an array length elsewhere.

One read is enough if the program asks for its own row numbers. An
added row changes `const ROWS: [u8; 5] = [0; line!() as usize];`
further down, and also what `Location::caller()` returns. We assume
that nothing in the crate depends on the position of its source.

[Inventory validation](../src/steps/audit/listing.rs) starts again
from the source map and item definitions. It checks the normalized
text, every line boundary, load count, module entries, heading
multiplicity and the definition and interval of every record.
A generated derive method has no editable body of its own. It
contributes neither a column nor a notice.

**Why the entire file?** A macro can distinguish the literal
containing U+0000 from one containing its control picture U+2400.
Replacing the former by the latter in a type alias can change a
later `Option<i32>` to `Option<String>`. The function itself can
be letter for letter the same. A copy becomes a move.

For a drawing require the XML character map to fix every character
of the selected normalized file. Check this before omitting even
a directive comment or a [helper](19-hide.md). Escaping an ampersand or encoding a tab with
a character reference recovers the original character. Substituting
a visible symbol for an XML-forbidden character does not. On the
writing side check the map used by the serializer. On the reading
side compare the independently predicted display sequence with the
file and check every displayed row. Any difference requiring a
substitute rules out **all** drawings in the file. The listing can
still display the symbols with the omission notice.

**Selection lemma.** The [launcher](../src/steps/selection.rs)
creates a private staging directory per invocation. For Cargo source
selection, quantify only over driver sessions that stage a result
there. Each has loaded the selected file for that session. The
[staging rule](../src/steps/selection.rs) treats a non-executable target
as a library and an executable with `CARGO_BIN_NAME` as a binary.
An executable without that marker, in particular a build script,
does not stage a candidate. Neither do other invocations of Cargo.
A module may also be compiled by `build.rs` with a different
definition of a type. The edit claim for the selected compilation
says nothing about the result of making that edit in such a second
compilation.

With an explicit file there must be one answer. A single crate can
read both its root and the selected module, so uniqueness alone
proves too little. Compare the selected identity in the staged
answer against the original `--file` path
held by the launcher, independently of the driver's choice. A
direct driver checks that identity before writing. For the default
root prefer a unique library, otherwise a unique binary. In the
presence of other candidates check that none of their input lists
contains the selected root. Sharing or a tie fails the command.
Only after Cargo reports success may the
selected result and its own advice be delivered. Thus a late error
in the same target or another target cannot leave a new published
answer. Together these lemmas give S.

## R · Which version reached the reader?

**One record.** The [page check](../src/steps/audit/mod.rs) takes
ownership of the proposed strings. The parsed nodes, captions and
coordinates it checks describe those strings. Only their successful
check permits serialization. The [limit](../src/steps/audit/capacity.rs)
measures the resulting bytes, including JSON escaping and the final
newline. A smaller answer is an entirely new checked page with an
explicit decision for each omitted drawing. No prefix is an answer.

The launcher stages precisely this string. For the stream route
the receiver drains both output streams while sending input. A read
error, excess beyond the bound, failed process, empty answer or
incomplete JSON precludes success. At the bound a reader still
requires EOF. Deserialization demands both panels, the height and
the inventory. Absent optional lists mean empty lists. An error is
reported through the host's error channel. Pages have no dependence
on the order in which separate targets finished.

**Command.** In `--write-to-cwd` mode both temporary files are
written before publication. `rustviz svg` likewise reports success
only after both writes and reports notices on stderr or as a JSON
list on request. For raw files take a pair only from a successful
command, with distinct destinations and a single writer. The two
filesystem operations are not a transaction. `rustviz html` embeds
the pair in one document. It inserts host classes at the SVG roots,
escapes the title and encodes the notices as text with code spans.
Removing those classes and reading the text reverses the operation.
A failed command does not certify pre-existing files.

**Book.** Both files must be written below the configured book
source before inserting a figure. An error becomes a diagnostic
whose newlines and markup are escaped so that Markdown cannot turn
its contents into a different explanation. A chapter, its front-page
copy and the combined print page may require different prefixes.
The [loader](../../mdbook-rustviz/src/theme.js) resolves the two
URLs relative to the actual page, inside an inert template before
fetching either.

A counter distinguishes positions in a book but can survive a
rebuild. For code C and timeline T assign the pair one version
`SHA256(C · NUL · T)`. Since neither XML string contains NUL, equal
inputs to the digest determine both strings separately. Assume
distinct pairs encountered have distinct versions. The chapter,
both URLs and both root decorations carry this version. Keep
both objects hidden until both have loaded. Require the designated
panel roles and the matching version in both accessible documents.
An error or mismatch replaces the pair with a sentence. Thus even
an old chapter fetching a new timeline cannot exhibit a mixed
pair. A local `file:` browser may deny access to the subdocuments.
In that case require a single unchanging book directory from one
build. Interactive links require access to both documents.

**Playground.** The service constructs one response with the panels
and notices from one library result. A client accepts a complete pair
and a list of strings. For a [prebuilt page](../../playground/frontend/scripts/prerender.ts)
the CLI must have succeeded on that exact example. The
[cache](../../playground/frontend/src/svgCache.ts) tests the source
for equality on a prebuilt hit. A runtime entry is keyed by the
digest of the JSON encoding of the build version and document.
The version includes the tool and curated output fingerprints.
Assume matching deployments, faithful storage and distinct keys for
the inputs encountered. A missing, malformed or unavailable entry
is a miss.

Associate one fresh identity with a request and its immutable source
snapshot. Starting a new request replaces the identity. An edit
revokes it and retires the old display. After an asynchronous lookup
or response, including failure, install a result only while the
identity is current. By induction on editor actions and completions,
a ready display belongs to the last still-current submission. Even
a completion racing cancellation has to pass that test. The panels,
notes and snapshot change as one display value. The display's
cleanup releases the old hover bindings.

**End of the claim.** Removing host-only attributes and the
presentation of inline code recovers the public data. The
[helper](../../rustviz-lib/src/helpers.js) reads the checked details
and ranges from the marks in this pair. The argument assumes
conforming JSON, XML, HTML and browser implementations, the supplied
stylesheet and helper, and a host that serves complete assets as
built. It does not infer successful pointer interaction, font
coverage or legibility at every zoom from a syntactically correct
SVG. These need browser checks. S assumes a stable filesystem,
ordinary loader-backed sources, deterministic expansion on a
repeated compilation and the stated Cargo check. Changes to unrelated
inputs, arbitrary build tools, additional configurations and
procedural macros that fabricate source positions are outside it.
A and B retain their own premises. In particular a one-edit borrow
answer is no promise that every lint, test or other compilation of
the edited project will succeed.
