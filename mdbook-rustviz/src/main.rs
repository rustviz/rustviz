#[macro_use]
extern crate log;
extern crate env_logger;
#[macro_use]
extern crate clap;

use std::process;
use std::error::Error;
use mdbook_preprocessor::Preprocessor;

mod cli;
mod cfg;
mod preprocessor;

pub type Result<Ok = (), Err = Box<dyn Error>> = std::result::Result<Ok, Err>;


fn main() -> Result {
	// `cli::init()` no longer returns Result — clap handles
	// --help/--version/usage internally and exits with the right
	// status code before we get here.
	let opts = cli::init();
	env_logger::init();


	let rv = preprocessor::RustvizPlugin;
	if let Some(cli::Commands::Supports { renderer }) = opts.command {
		process::exit(if rv.supports_renderer(&renderer)? { 0 } else { 1 });
	}
	rv.handle_preprocessing()?;
	Ok(())
}
