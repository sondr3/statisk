use std::{io, path::PathBuf};

use clap::{Command, Parser, Subcommand, ValueHint};
use clap_complete::{Generator, Shell, generate};

#[derive(Debug, Parser)]
#[command(version, about, author)]
#[clap(args_conflicts_with_subcommands = true)]
pub struct Options {
    #[arg(long, short, global = true)]
    pub verbose: bool,
    /// Port to serve the site on
    #[arg(long, short, global = true, default_value_t = 3000)]
    pub port: u16,
    /// Open the site in the browser once it is being served
    #[arg(long, short, global = true)]
    pub open: bool,
    /// Directory to run in
    #[arg(value_hint = ValueHint::DirPath, value_name = "dir", global = true)]
    pub dir: Option<PathBuf>,
    /// Configuration management
    #[command(subcommand)]
    pub cmd: Option<Cmds>,
}

#[derive(Subcommand, Debug)]
pub enum Cmds {
    /// Build, serve and rebuild on changes
    Dev,
    /// Build for production
    Build,
    /// Build for production and serve the result
    Serve,
    /// Build for production without writing anything
    Check,
    /// Remove the output directory
    Clean,
    /// Print completions
    Completion {
        /// Shell to generate completion for
        #[clap(value_enum)]
        shell: Shell,
    },
}

pub fn print_completion<G: Generator>(generator: G, app: &mut Command) {
    generate(
        generator,
        app,
        app.get_name().to_string(),
        &mut io::stdout(),
    );
}
