use slint_build::{CompilerConfiguration, EmbedResourcesKind};

fn main() -> Result<(), slint_build::CompileError> {
	println!("cargo:rerun-if-changed=ui");
	// Fonts are embedded so the binary does not depend on the source tree or on system fonts.
	let config = CompilerConfiguration::new()
		.with_style("fluent".to_owned())
		.embed_resources(EmbedResourcesKind::EmbedFiles);
	slint_build::compile_with_config("ui/app.slint", config)
}
