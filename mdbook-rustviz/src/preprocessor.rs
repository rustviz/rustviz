extern crate semver;
extern crate pulldown_cmark;
extern crate pulldown_cmark_to_cmark;

// mdbook 0.5 split its API into per-purpose crates. Preprocessors
// pull `Book`/`BookItem`/`Chapter` + the `Preprocessor` trait from
// `mdbook-preprocessor`; the markdown helpers (notably
// `new_cmark_parser`) moved into `mdbook-markdown`. Errors surface
// as `anyhow::Error` (re-exported under `errors::Error`).
//
// 0.4's `CmdPreprocessor::parse_input(stdin)` helper was retired:
// in 0.5 `CmdPreprocessor` is the *invocation*-side type (used by
// mdbook to spawn a preprocessor), not the parsing-side helper a
// preprocessor would use to read stdin. The wire format is just a
// JSON-encoded `(PreprocessorContext, Book)` tuple, so we
// deserialize that directly with serde_json.
use mdbook_preprocessor::book::{Book, BookItem, Chapter};
use mdbook_preprocessor::errors::Error;
use mdbook_preprocessor::{Preprocessor, PreprocessorContext};

use crate::Result;
use crate::cfg::Cfg;

use core::str;
use std::path::{Path, PathBuf};
use std::fs;
use rustviz_lib::{key, Rustviz};

/// Keeps the embedded panels on the book's theme (see the file).
const THEME_JS: &str = include_str!("theme.js");

/// RustViz version stamped on figure ids and telemetry events.
const RV_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Book-wide telemetry settings, `None` unless `telemetry-endpoint` is set.
pub struct Telemetry {
	/// `<script>` tags (config + rv-telemetry.js) added to every chapter.
	script: String,
}

impl Telemetry {
	pub fn from_cfg(cfg: &Cfg) -> Option<Telemetry> {
		let endpoint = cfg.telemetry_endpoint.trim();
		if endpoint.is_empty() {
			return None;
		}
		let consent = match cfg.telemetry_consent.as_str() {
			"notice" => "notice",
			"opt-in" => "opt-in",
			other => {
				warn!("telemetry-consent = {:?} is not \"opt-in\" or \"notice\"; using \"opt-in\"", other);
				"opt-in"
			}
		};
		let mut config = serde_json::json!({
			"endpoint": endpoint,
			"consent": consent,
			"rvVersion": RV_VERSION,
		});
		if !cfg.telemetry_respect_privacy_signals {
			config["respectPrivacySignals"] = false.into();
		}
		if !cfg.telemetry_privacy_url.is_empty() {
			config["privacyUrl"] = cfg.telemetry_privacy_url.clone().into();
		}
		if !cfg.telemetry_surface.is_empty() {
			config["surface"] = cfg.telemetry_surface.clone().into();
		}
		if !cfg.telemetry_study_text.is_empty() {
			config["studyText"] = cfg.telemetry_study_text.clone().into();
		}
		// `</` can't appear inside a <script> element's text.
		let config = config.to_string().replace("</", "<\\/");
		Some(Telemetry {
			script: format!(
				"<script>window.RV_TELEMETRY_CONFIG = {};</script>\n<script>\n{}\n</script>\n",
				config,
				rustviz_lib::TELEMETRY_JS
			),
		})
	}
}

/// figure_id of a snippet: the first 16 hex digits of
/// SHA-256(snippet + "\n" + RustViz version). rv-telemetry.js computes the
/// same for playground programs; keep the two in sync.
pub fn figure_id(code: &str) -> String {
	use sha2::{Digest, Sha256};
	let digest = Sha256::digest(format!("{}\n{}", code, RV_VERSION).as_bytes());
	digest.iter().take(8).map(|b| format!("{:02x}", b)).collect()
}

/// `<script>…</script>` block carrying the tooltip + cross-panel
/// highlighting glue and the theme sync. The helpers JS lives in
/// `rustviz-lib/src/helpers.js` and is shared with the `rustviz` CLI's
/// `--html` mode — keep the SVG schema in sync with both consumers.
fn helpers_script() -> String {
    format!("<script>\n{}\n{}\n</script>", rustviz_lib::HELPERS_JS, THEME_JS)
}

pub struct RustvizPlugin {
	src_dir: PathBuf
}

impl RustvizPlugin {
	pub fn new(path: &Path) -> RustvizPlugin {
		
		RustvizPlugin {
			src_dir: PathBuf::from(path).join("src"),
		}
	}

	pub fn handle_preprocessing(&self) -> Result {
		use std::io::{stdin, stdout};
		use semver::{Version, VersionReq};

		// Wire format is JSON: `[PreprocessorContext, Book]` — see
		// mdbook-driver/src/builtin_preprocessors/cmd.rs for the
		// matching `serde_json::to_writer(writer, &(ctx, book))`.
		let (ctx, book): (PreprocessorContext, Book) =
			serde_json::from_reader(stdin())?;
		let current = Version::parse(&ctx.mdbook_version)?;
		let built = VersionReq::parse(&format!("~{}", mdbook_preprocessor::MDBOOK_VERSION))?;

		if ctx.mdbook_version != mdbook_preprocessor::MDBOOK_VERSION && !built.matches(&current) {
			warn!(
			      "The {} plugin was built against version {} of mdbook, \
				      but we're being called from version {}, so may be incompatible.",
			      self.name(),
			      mdbook_preprocessor::MDBOOK_VERSION,
			      ctx.mdbook_version
			);
		}
		let processed_book = self.run(&ctx, book)?;
		serde_json::to_writer(stdout(), &processed_book)?;
		Ok(())
	}
}


impl Preprocessor for RustvizPlugin {
	fn name(&self) -> &str { "rustviz" }

	// 0.5 changed the return type from `bool` to `Result<bool>` so
	// preprocessors can fail cleanly during the renderer-compat
	// probe — we don't have a failure mode here, so just wrap.
	fn supports_renderer(&self, renderer: &str) -> mdbook_preprocessor::errors::Result<bool> {
		Ok(renderer != "not-supported")
	}


	fn run(&self, ctx: &PreprocessorContext, mut book: Book) -> Result<Book, Error> {
		use std::fs;
		let assets_dir = self.src_dir.join("examples");
		if let Err(err) = fs::create_dir(self.src_dir.join("examples")){
			warn!("Error creating assets directory: {}", err);
		}
		else {
			info!("Assets dir created successfully.")
		}

		
		let mut ex_counter :u32 = 0;
		
		// 0.5 dropped the `get_preprocessor` shortcut. `Config::get`
		// is now generic and serde-deserializes the value, taking a
		// dotted key path like `preprocessor.<name>`. Same end
		// result, just routed through serde directly.
		let cfg: Cfg = match ctx.config.get::<Cfg>(&format!("preprocessor.{}", self.name())) {
			Ok(Some(c)) => c,
			Ok(None) => Cfg::default(),
			Err(e) => {
				error!("{}", e);
				Cfg::default()
			}
		};

		let telemetry = Telemetry::from_cfg(&cfg);
		// figure_id -> snippet, written for the analysis (re-rendering a
		// figure from its id) only when telemetry is on.
		let mut manifest = serde_json::Map::new();

		book.for_each_mut(|item| {
			    if let BookItem::Chapter(chapter) = item {
				    let _ = process_code_blocks(chapter, &cfg, telemetry.as_ref(), &mut manifest, &assets_dir, &mut ex_counter).map(|s| {
					                                              chapter.content = s;
					                                              trace!("chapter '{}' processed", &chapter.name);
				                                              })
				                                              .map_err(|err| {
					                                              error!("I'm blue dabodee {}", err);
				                                              });
			    }
		    });

		if telemetry.is_some() {
			let json = serde_json::json!({ "rv_version": RV_VERSION, "figures": manifest });
			if let Err(e) = fs::write(assets_dir.join("rv-figures.json"), format!("{:#}\n", json)) {
				warn!("error writing the figure manifest: {}", e);
			}
		}

		// could add some callbacks here to delete the examples directory - not necessary though
		Ok(book)
	}
}




fn html_escape(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Unpadded base64url (RFC 4648 section 5) of `bytes`. The playground's
/// decoder (`playground/frontend/src/linkCode.ts`) must stay in sync.
fn base64url(bytes: &[u8]) -> String {
	const ALPHABET: &[u8; 64] =
		b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
	let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
	for chunk in bytes.chunks(3) {
		let n = (chunk[0] as u32) << 16
			| (*chunk.get(1).unwrap_or(&0) as u32) << 8
			| *chunk.get(2).unwrap_or(&0) as u32;
		for i in 0..=chunk.len() {
			out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
		}
	}
	out
}

/// One key per chapter, even if several figures have a button. The
/// book's print view concatenates chapters, so use a book-wide id.
struct DrawingKey {
    id: String,
    css: Option<String>,
}

impl DrawingKey {
    fn button(&mut self, timeline: &str) -> String {
        if !timeline.contains("data-rv-kind=") {
            return String::new();
        }
        // The SVGs are separate documents. Bring the artist's own
        // stylesheet (including all five palettes) into the host too.
        if self.css.is_none() {
            let Some((css, _)) = timeline
                .split_once("<style><![CDATA[")
                .and_then(|(_, rest)| rest.split_once("]]></style>"))
            else {
                warn!("Missing RustViz stylesheet, omitting the drawing key");
                return String::new();
            };
            self.css = Some(css.to_owned());
        }
        key::BUTTON.replace("rv-drawing-key", &self.id)
    }

    fn append_to(self, chapter: &mut String) {
        if let Some(css) = self.css {
            let styles = key::CSS;
            let key = key::POPOVER.replace("rv-drawing-key", &self.id);
            // mdBook indexes even hidden text in the last section. Mount
            // the key from a template in theme.js to keep it out of search.
            chapter.push_str(&format!(r#"

<style>
{css}
{styles}
</style>
<script type="text/html" class="rv-key-template">{key}</script>
"#));
        }
    }
}

/// Encode the original source verbatim. An empty URL disables just the link.
fn playground_link(playground_url: &str, code: &str) -> String {
	if playground_url.is_empty() {
		return String::new();
	}
	format!(
		"<a class=\"rv-playground-link\" href=\"{}#code={}\" target=\"_blank\" rel=\"noopener\" \
		style=\"color: inherit; opacity: 0.75\">Open in Playground &#8599;</a>",
		html_attr_escape(playground_url),
		base64url(code.as_bytes())
	)
}

fn html_attr_escape(s: &str) -> String {
	html_escape(s).replace('"', "&quot;")
}

/// The `width="Npx"` of an SVG's root element.
fn svg_width(svg: &str) -> Option<u32> {
	let root = &svg[svg.find("<svg")?..];
	let root = &root[..root.find('>')?];
	let at = root.find(" width=\"")? + 8;
	root[at..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// The figure: the code panel and the timeline side by side. The timeline
/// keeps its full width (it can't be read squeezed), and the code panel's
/// wrapper takes the rest, scrolling sideways when a line is too long
/// (#816). It never gets less than half the row, or its own width when
/// that is less (#1212): a timeline about as wide as the content column
/// left it ~30px, with the code scrolled out of view. When both don't
/// fit, the whole figure scrolls sideways instead. Let the wrapper grow,
/// keeping both SVGs at their natural scale so code and marks line up.
fn figure_div(id_attr: &str, height: i32, dir: &str, code_width: Option<u32>) -> String {
	let floor = code_width.map_or("50%".to_owned(), |w| format!("min(50%, {}px)", w));
	format!("<div class=\"flex-container vis_block rv-figure\"{}
      style=\"position:relative; display: flex; flex-direction: row; justify-content: flex-start; flex-wrap: nowrap; flex-shrink: 0; overflow-x: auto; overflow-y: hidden; height: {}px\">
      <div style=\"flex: 1 1 auto; min-width: {}; overflow-x: auto; overflow-y: hidden\">
      <object type=\"image/svg+xml\" class=\"{} code_panel\" data=\"examples/{}/vis_code.svg\" style=\"display: block\"></object>
      </div>
      <object type=\"image/svg+xml\" class=\"{} tl_panel\" data=\"examples/{}/vis_timeline.svg\" style=\"width: auto; flex-grow: 0; flex-shrink: 0\" onmouseenter=\"helpers('{}')\"></object>
      </div>", id_attr, height, floor, dir, dir, dir, dir, dir)
}

fn page_notes(notes: &[String]) -> String {
	notes.iter().map(|note| format!(
		"<div class=\"rv-note\" style=\"overflow-wrap: anywhere\">{}</div>\n", rustviz_lib::note_html(note)
	)).collect()
}

fn rustviz_handler(
    code_string: &str,
    a_dir: &Path,
    ex_counter: u32,
    playground_url: &str,
    figure_id: Option<&str>,
    key: &mut DrawingKey,
) -> String {
	// create new example directory: src/assets/example-x/
	let example_dir_str = format!("example-{}", ex_counter);
	let example_dir = a_dir.join(example_dir_str.clone());

	if let Err(err) = fs::create_dir(example_dir.clone()){
		info!("Error creating example directory: {}", err);
	}  

  match Rustviz::new(code_string) {
    Ok(rv) => {
      // write strings to file
      let timeline = rv.timeline_panel_string();
      let panels = fs::write(example_dir.join("vis_code.svg"), rv.code_panel_string())
        .and_then(|()| fs::write(example_dir.join("vis_timeline.svg"), &timeline));
      if let Err(e) = panels {
        warn!("example {} failed to write both panels: {}", ex_counter, e);
        return format!("<p>Error writing visualization</p>\n<pre>{}</pre>", html_escape(&e.to_string()));
      }

      info!("successfully created visualization for example {}", ex_counter);
      // Only with telemetry on: names the figure in usage events.
      let id_attr = figure_id.map(|id| format!(" data-rv-figure-id=\"{}\"", id)).unwrap_or_default();
      let visualization_div = figure_div(&id_attr, rv.height(), &example_dir_str, svg_width(&rv.code_panel_string()));
    
      let button = key.button(&timeline);
      let link = playground_link(playground_url, code_string);
      let notes = page_notes(rv.notes());
      format!(r#"{notes}{visualization_div}
<div class="rv-playground-row">{button}{link}</div>"#)
    }
    Err(e) =>{
      warn!("example {} failed: {}", ex_counter, e);
      warn!("example code {}", code_string);
      // The message is multi-line rustc output full of `<`/`>` (generics,
      // `&str`), so escape it and keep its layout.
      format!(
        "<p><b>Error generating visualization</b></p>\n<pre>{}</pre>",
        html_escape(&e.to_string())
      )
    }
  }
}

fn process_code_blocks(
chapter: &Chapter,
cfg: &Cfg,
telemetry: Option<&Telemetry>,
manifest: &mut serde_json::Map<String, serde_json::Value>,
assets_dir: &PathBuf,
// pulldown-cmark-to-cmark 11+ widened its error type from
// `std::fmt::Error` to its own enum (so it can surface things like
// "wrote bad reference link" alongside formatter failures). Switch
// the return type accordingly; the caller already prints it via
// `Display`.
ex_counter: &mut u32) -> Result<String, pulldown_cmark_to_cmark::Error> {

	// pulldown-cmark 0.10+ split end-tags into a separate `TagEnd`
	// enum (start-tags carry data like the code-block language;
	// end-tags don't need it). We don't have to re-check the
	// language at the close because our state machine already
	// remembers we're inside an `rv` block.
	use pulldown_cmark::{CodeBlockKind, Event, CowStr, Tag, TagEnd};
	use pulldown_cmark_to_cmark::cmark;

	enum State {
		None,
		Open,
		Closing,
	}

	let mut state = State::None;
	let mut key = DrawingKey { id: format!("rv-drawing-key-{ex_counter}"), css: None };
	// Only extend into the gutters with room for the 900px figure,
	// the 300px sidebar and mdBook's padding and resize handle.
	let mut buf = format!(
		"<style>
        .rv-figure, .rv-playground-row {{ margin-inline: -75px; }}
        .rv-figure {{ background: var(--rv-bg); }}
        .rv-playground-row {{ display: flex; gap: 8px; flex-wrap: wrap; align-items: center; margin-top: .3em; font-size: .85em; }}
        .rv-playground-row:empty, html:not(.js) .rv-key-open {{ display: none; }}
        .rv-playground-link {{ margin-inline-start: auto; }}
        @media (max-width: 1248px) {{ .rv-figure, .rv-playground-row {{ margin-inline: 0; }} }}
        </style>\n{}\n{}",
		helpers_script(),
		telemetry.map_or("", |t| t.script.as_str())
	); // inject the helpers script (and, if configured, telemetry) directly into the page
	// The curly_quotes setting is left at false so that people can
	// set it in book.toml (mdBook will apply the setting when it
	// parses our output). It is important to use new_cmark_parser so
	// that we parse things like tables consistently with mdBook.
	// Use mdbook-markdown's parser so we stay in lockstep with the
	// pulldown-cmark feature flags mdbook itself enables (tables,
	// footnotes, strikethrough, etc.) — drift here would parse a
	// chapter differently than the renderer that ultimately sees
	// our output. `MarkdownOptions::default()` mirrors mdbook 0.5's
	// own defaults (smart-punctuation, definition-lists, admonitions
	// all on); the prior `false` arg is gone in the 0.5 API.
	let parser = mdbook_markdown::new_cmark_parser(
		&chapter.content,
		&mdbook_markdown::MarkdownOptions::default(),
	);
	// Clippy false-positive issue:
	// https://github.com/rust-lang/rust-clippy/issues/9211#issuecomment-1335173323
	#[allow(clippy::unnecessary_filter_map)]
	let events = parser.filter_map(|e| {
		                use State::*;
		                use CowStr::*;
		                use CodeBlockKind::*;
		                use Tag::{CodeBlock, Paragraph};


						// info!("event {:#?}", e);

		                match (&e, &mut state) {
			                (Event::Start(CodeBlock(Fenced(Borrowed(mark)))), None) if mark == &cfg.code_block => {
			                   state = Open;
			                   Some(Event::Start(Paragraph))
		                   },

		                   (Event::Text(Borrowed(text)), Open) => {
                          state = Closing;
                          let fid = telemetry.map(|_| figure_id(text));
                          if let Some(id) = &fid {
                              manifest.insert(id.clone(), text.to_string().into());
                          }
                          let res = rustviz_handler(text, &assets_dir, *ex_counter, &cfg.playground_url, fid.as_deref(), &mut key);
                          *ex_counter += 1;
                          Some(Event::Html(res.into()))
		                   },

		                   // 0.13: `Event::End` takes `TagEnd::CodeBlock`
		                   // (no language payload — the language was on
		                   // the matching `Tag::CodeBlock` start). We're
		                   // already gated by the `Closing` state set
		                   // when our `rv` opener fired, so the bare
		                   // `TagEnd::CodeBlock` is enough.
		                   (Event::End(TagEnd::CodeBlock), Closing) => {
                          state = None;
                          Some(Event::End(TagEnd::Paragraph))
		                   },
		                   _ => Some(e),
		                }
	                });
	cmark(events, &mut buf)?;
	key.append_to(&mut buf);
	Ok(buf)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::cfg::DEFAULT_PLAYGROUND_URL;

	#[test]
	fn base64url_matches_known_vectors() {
		assert_eq!(base64url(b""), "");
		assert_eq!(base64url(b"a"), "YQ");
		assert_eq!(base64url(b"ab"), "YWI");
		assert_eq!(base64url(b"abc"), "YWJj");
		// bytes that are `+` and `/` in standard base64
		assert_eq!(base64url(&[0xfb, 0xff, 0xbf]), "-_-_");
		assert_eq!(base64url("héllo".as_bytes()), "aMOpbGxv");
	}

	#[test]
	fn code_panel_keeps_a_floor_next_to_a_wide_timeline() {
		// #1212: the code panel's wrapper gets at least half the row (or
		// its own width), and the figure scrolls when both don't fit.
		let svg = "<svg width=\"715px\" height=\"455px\" xmlns=\"http://www.w3.org/2000/svg\">";
		assert_eq!(svg_width(svg), Some(715));
		let div = figure_div("", 455, "example-0", svg_width(svg));
		assert!(div.contains("min-width: min(50%, 715px)"), "{}", div);
		assert!(!div.contains("min-width: 0;"), "{}", div);
		assert!(div.contains("flex-shrink: 0; overflow-x: auto; overflow-y: hidden; height: 455px"), "{}", div);
		assert!(figure_div("", 1, "e", None).contains("min-width: 50%"));
	}

	#[test]
	fn figures_share_one_key_and_the_actual_panel_styles() {
		let mut key = DrawingKey { id: "rv-drawing-key-7".into(), css: None };
		let mut chapter = String::new();
		assert!(key.button("<svg/>").is_empty());
		assert!(key.button(r#"<svg><g data-rv-kind="line"/></svg>"#).is_empty());
		let timeline = r#"<svg><style><![CDATA[.artist { fill: red; }]]></style><g data-rv-kind="dot"/></svg>"#;
		for _ in 0..2 {
			let button = key.button(timeline);
			assert!(button.contains(r#"popovertarget="rv-drawing-key-7""#));
			chapter.push_str(&button);
		}
		key.append_to(&mut chapter);
		assert_eq!(chapter.matches(r#"id="rv-drawing-key-7""#).count(), 1);
		assert_eq!(chapter.matches(".artist { fill: red; }").count(), 1);
		assert!(chapter.contains(r#"aria-labelledby="rv-drawing-key-7-title""#));
	}

	#[test]
	fn link_encodes_source_verbatim() {
		let code = "// rustviz: hide\nlet s = \"h\\\"é\";\n";
		let html = playground_link("https://example.org/pg/", code);
		let expect = format!("href=\"https://example.org/pg/#code={}\"", base64url(code.as_bytes()));
		assert!(html.contains(&expect), "{}", html);
		assert!(html.contains("class=\"rv-playground-link\""));
		assert!(html.contains("rel=\"noopener\""));
	}

	#[test]
	fn empty_url_disables_link() {
		assert_eq!(playground_link("", "fn main() {}"), "");
	}

	#[test]
	fn notices_are_plain_text_and_silent_omissions_stay_silent() {
		assert!(page_notes(&[]).is_empty());
		let s = page_notes(&["Skipped <T> & x".to_owned(), "Outside `path::<T>`".to_owned()]);
		assert!(s.contains("<code dir=\"auto\">path::&lt;T&gt;</code>"));
		assert!(s.contains("Skipped &lt;T&gt; &amp; x</div>"), "{}", s);
		assert_eq!(s.matches("class=\"rv-note\"").count(), 2);
	}

	#[test]
	fn pages_carry_the_theme_sync() {
		let s = helpers_script();
		assert!(s.contains("function helpers("));
		// every mdBook theme is passed on to the panels
		for t in ["'light'", "'rust'", "'coal'", "'navy'", "'ayu'"] {
			assert!(s.contains(t), "{}", t);
		}
		assert!(s.contains("setAttribute('data-rv-theme', theme)"));
		assert!(!s.contains("</script>\n</script>"));
		assert!(!THEME_JS.contains("</script"));
	}

	#[test]
	fn telemetry_is_off_by_default() {
		let cfg = Cfg::default();
		assert_eq!(cfg.telemetry_endpoint, "");
		assert_eq!(cfg.telemetry_consent, "opt-in");
		assert!(cfg.telemetry_respect_privacy_signals);
		assert!(Telemetry::from_cfg(&cfg).is_none());
		// the default page carries no trace of it
		assert!(!helpers_script().contains("rvTelemetry ="));
		assert!(!helpers_script().contains("RV_TELEMETRY_CONFIG"));
	}

	#[test]
	fn telemetry_config_is_injected_when_set() {
		let t: toml::value::Table = toml::from_str(
			"telemetry-endpoint = \"https://events.example.org\"\n\
			 telemetry-consent = \"notice\"\n\
			 telemetry-privacy-url = \"https://example.org/privacy/</script>\"\n\
			 telemetry-surface = \"tutorial\"",
		).unwrap();
		let cfg = Cfg::try_from(t).unwrap();
		let s = Telemetry::from_cfg(&cfg).unwrap().script;
		assert!(s.contains("\"endpoint\":\"https://events.example.org\""), "{}", s);
		assert!(s.contains("\"consent\":\"notice\""));
		assert!(s.contains("\"surface\":\"tutorial\""));
		assert!(s.contains(&format!("\"rvVersion\":\"{}\"", RV_VERSION)));
		assert!(s.contains("window.rvTelemetry = {"));
		// the URL's `</script>` can't close the config's script element
		assert_eq!(s.matches("</script>").count(), 2, "{}", s);
		// an unknown consent mode falls back to opt-in
		let t: toml::value::Table = toml::from_str(
			"telemetry-endpoint = \"https://e.example\"\ntelemetry-consent = \"yes\"").unwrap();
		let s = Telemetry::from_cfg(&Cfg::try_from(t).unwrap()).unwrap().script;
		assert!(s.contains("\"consent\":\"opt-in\""));
	}

	#[test]
	fn telemetry_privacy_signals_are_respected_unless_turned_off() {
		let t: toml::value::Table = toml::from_str("telemetry-endpoint = \"https://e.example\"").unwrap();
		let s = Telemetry::from_cfg(&Cfg::try_from(t).unwrap()).unwrap().script;
		assert!(!s.contains("respectPrivacySignals\""), "default: the client's own default (respect) applies");
		let t: toml::value::Table = toml::from_str(
			"telemetry-endpoint = \"https://e.example\"\ntelemetry-respect-privacy-signals = false").unwrap();
		let cfg = Cfg::try_from(t).unwrap();
		assert!(!cfg.telemetry_respect_privacy_signals);
		let s = Telemetry::from_cfg(&cfg).unwrap().script;
		assert!(s.contains("\"respectPrivacySignals\":false"), "{}", s);
	}

	#[test]
	fn figure_ids_follow_the_shared_formula() {
		let id = figure_id("fn main() {}\n");
		assert_eq!(id.len(), 16);
		assert!(id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
		assert_ne!(id, figure_id("fn main() { }\n"));
		// `printf 'abc\n2.1.0' | shasum -a 256` = fd7e25f9ee13a174…
		if RV_VERSION == "2.1.0" {
			assert_eq!(figure_id("abc"), "fd7e25f9ee13a174");
		}
	}

	#[test]
	fn cfg_defaults_and_override() {
		assert_eq!(Cfg::default().playground_url, DEFAULT_PLAYGROUND_URL);
		let t: toml::value::Table = toml::from_str("playground-url = \"\"").unwrap();
		assert_eq!(Cfg::try_from(t).unwrap().playground_url, "");
	}
}
