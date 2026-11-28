use slint_build::{CompilerConfiguration, EmbedResourcesKind};

fn main() -> Result<(), slint_build::CompileError> {
	println!("cargo:rerun-if-changed=ui");
	println!("cargo:rerun-if-env-changed=PROFILE");
	// The testing backend finds elements through debug info; release builds do not carry it.
	let debug = std::env::var("PROFILE").is_ok_and(|p| p != "release");
	// Fonts are embedded so the binary does not depend on the source tree or on system fonts.
	let config = CompilerConfiguration::new()
		.with_style("fluent".to_owned())
		.with_debug_info(debug)
		.embed_resources(EmbedResourcesKind::EmbedFiles);
	slint_build::compile_with_config("ui/app.slint", config)
}
