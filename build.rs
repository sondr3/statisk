use std::env;
use std::fs::File;
use std::io::Error;
use std::path::Path;

use clap::{CommandFactory, ValueEnum};
use clap_complete::generate_to;
use clap_mangen::Man;

include!("src/cli.rs");

fn build_shell_completion(outdir: &Path) -> Result<(), Error> {
	let mut app = Options::command();
	let shells = Shell::value_variants();

	for shell in shells {
		generate_to(*shell, &mut app, "statisk", outdir)?;
	}

	Ok(())
}

fn build_manpages(outdir: &Path) -> Result<(), Error> {
	let app = Options::command();

	let file = outdir.join("statisk.1");
	let mut file = File::create(file)?;

	Man::new(app).render(&mut file)?;

	Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
	let Some(out_dir) = env::var_os("OUT_DIR") else {
		return Ok(());
	};

	let out_path = PathBuf::from(out_dir);
	let build_dir = out_path
		.ancestors()
		.find(|dir| dir.file_name().is_some_and(|name| name == "build"))
		.ok_or("could not find the build directory in OUT_DIR")?;
	let path = build_dir
		.parent()
		.and_then(Path::parent)
		.ok_or("could not find the target directory in OUT_DIR")?
		.join("assets");
	std::fs::create_dir_all(&path).unwrap();

	build_shell_completion(&path)?;
	build_manpages(&path)?;

	Ok(())
}
