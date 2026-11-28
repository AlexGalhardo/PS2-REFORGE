//! The release-content guard (TASK-423, `FR-GH-005`, `FR-GH-011`, D-15).
//!
//! The extension tree holds no song, chart, audio, image, archive, font, executable or model
//! weight, no file over 1 MiB, and no reference to a logo or an asset file in its code. The
//! scan runs on the real tree and, as mutations, on temporary copies that get one forbidden
//! item each: a scan that cannot fail would prove nothing.

use std::fs;
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 1024 * 1024;

const FORBIDDEN_EXTENSIONS: &[(&str, &str)] = &[
	("ogg", "audio"),
	("opus", "audio"),
	("mp3", "audio"),
	("wav", "audio"),
	("flac", "audio"),
	("m4a", "audio"),
	("aac", "audio"),
	("wma", "audio"),
	("mid", "song or chart"),
	("midi", "song or chart"),
	("chart", "song or chart"),
	("png", "image"),
	("jpg", "image"),
	("jpeg", "image"),
	("gif", "image"),
	("bmp", "image"),
	("ico", "image"),
	("svg", "image"),
	("webp", "image"),
	("tga", "image"),
	("dds", "image"),
	("ttf", "font"),
	("otf", "font"),
	("woff", "font"),
	("woff2", "font"),
	("zip", "archive"),
	("7z", "archive"),
	("rar", "archive"),
	("gz", "archive"),
	("tar", "archive"),
	("xz", "archive"),
	("bz2", "archive"),
	("iso", "disc image"),
	("chd", "disc image"),
	("exe", "executable"),
	("dll", "executable"),
	("so", "executable"),
	("safetensors", "model weights"),
	("onnx", "model weights"),
	("gguf", "model weights"),
	("pt", "model weights"),
	("pth", "model weights"),
	("ckpt", "model weights"),
	("h5", "model weights"),
	("tflite", "model weights"),
	("npz", "model weights"),
	("bin", "binary blob"),
];

const FORBIDDEN_NAMES: &[&str] = &["song.ini"];

fn magic_kind(head: &[u8]) -> Option<&'static str> {
	let starts = |m: &[u8]| head.starts_with(m);
	if starts(b"OggS") {
		Some("ogg audio")
	} else if starts(b"ID3") || (head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0) {
		Some("mp3 audio")
	} else if starts(b"RIFF") && head.get(8..12) == Some(b"WAVE") {
		Some("wav audio")
	} else if starts(b"fLaC") {
		Some("flac audio")
	} else if starts(b"MThd") {
		Some("midi")
	} else if starts(&[0x89, b'P', b'N', b'G']) {
		Some("png image")
	} else if starts(&[0xFF, 0xD8, 0xFF]) {
		Some("jpeg image")
	} else if starts(b"GIF8") {
		Some("gif image")
	} else if starts(b"PK\x03\x04")
		|| starts(b"7z\xBC\xAF")
		|| starts(b"Rar!")
		|| starts(&[0x1F, 0x8B])
	{
		Some("archive")
	} else if starts(b"\x7FELF") || starts(b"MZ") {
		Some("executable")
	} else if starts(b"GGUF") {
		Some("model weights")
	} else {
		None
	}
}

/// Every file under `dir`. Only the top-level `target` (build output) and `.git` are skipped;
/// a folder of that name deeper in the tree is scanned like any other.
fn files_under(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
	for entry in fs::read_dir(dir).expect("read dir") {
		let path = entry.expect("entry").path();
		let name = path
			.file_name()
			.map_or_default(|n| n.to_string_lossy().into_owned());
		if path.is_dir() {
			let top_level = path.parent() == Some(root);
			if !(top_level && (name == "target" || name == ".git")) {
				files_under(root, &path, out);
			}
		} else {
			out.push(path);
		}
	}
}

/// Every finding in the tree at `root`, as `relative path: reason`.
fn scan(root: &Path) -> Vec<String> {
	let mut files = Vec::new();
	files_under(root, root, &mut files);
	let mut findings = Vec::new();
	for path in files {
		let relative = path
			.strip_prefix(root)
			.expect("inside")
			.to_string_lossy()
			.replace('\\', "/");
		let name = path
			.file_name()
			.map_or_default(|n| n.to_string_lossy().to_ascii_lowercase());
		let extension = path
			.extension()
			.map(|e| e.to_string_lossy().to_ascii_lowercase());
		if let Some(ext) = extension.as_deref()
			&& let Some((_, kind)) = FORBIDDEN_EXTENSIONS.iter().find(|(e, _)| *e == ext)
		{
			findings.push(format!("{relative}: {kind} by extension"));
		}
		if FORBIDDEN_NAMES.contains(&name.as_str()) {
			findings.push(format!("{relative}: forbidden file name"));
		}
		let length = fs::metadata(&path).expect("metadata").len();
		if length > MAX_FILE_BYTES {
			findings.push(format!("{relative}: over 1 MiB"));
		}
		let mut head = vec![0u8; 16];
		let read = {
			use std::io::Read;
			fs::File::open(&path)
				.and_then(|mut f| f.read(&mut head))
				.expect("read head")
		};
		if let Some(kind) = magic_kind(&head[..read]) {
			findings.push(format!("{relative}: {kind} by content"));
		}
		let in_code = relative.starts_with("src/")
			|| relative.starts_with("i18n/")
			|| relative == "Cargo.toml";
		if in_code && length <= MAX_FILE_BYTES {
			let text = fs::read_to_string(&path).unwrap_or_default();
			let lower = text.to_ascii_lowercase();
			if has_word(&lower, "logo") {
				findings.push(format!("{relative}: mentions a logo"));
			}
			if text.contains("include_bytes!") {
				findings.push(format!("{relative}: embeds a binary file"));
			}
			for (at, _) in text.match_indices("include_str!(") {
				let call = &text[at..text.len().min(at + 60)];
				if !call.contains("../i18n/") {
					findings.push(format!("{relative}: embeds a file outside i18n/"));
				}
			}
		}
	}
	findings.sort();
	findings
}

fn copy_tree(from: &Path, to: &Path) {
	let mut files = Vec::new();
	files_under(from, from, &mut files);
	for file in files {
		let target = to.join(file.strip_prefix(from).expect("inside"));
		fs::create_dir_all(target.parent().expect("parent")).expect("dirs");
		fs::copy(&file, &target).expect("copy");
	}
}

fn tree() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_real_tree_is_clean() {
	let refused: Vec<String> = FORBIDDEN_EXTENSIONS
		.iter()
		.map(|(e, k)| format!(".{e} ({k})"))
		.collect();
	println!("refused kinds by extension: {}", refused.join(", "));
	println!(
		"refused by content: ogg, mp3, wav, flac, midi, png, jpeg, gif, archives, executables, model weights; and any file over 1 MiB"
	);
	let findings = scan(&tree());
	assert!(
		findings.is_empty(),
		"forbidden content in the tree: {findings:#?}"
	);
}

#[test]
fn each_forbidden_kind_makes_the_scan_fail() {
	let copy = tempfile::tempdir().expect("tempdir");
	copy_tree(&tree(), copy.path());
	assert_eq!(
		scan(copy.path()),
		Vec::<String>::new(),
		"the copy starts clean"
	);

	for name in [
		"x.ogg",
		"x.chart",
		"x.mid",
		"x.safetensors",
		"x.onnx",
		"x.png",
		"x.mp3",
		"x.wav",
		"x.zip",
		"x.gguf",
		"x.pt",
		"x.ttf",
		"x.svg",
		"song.ini",
		"X.OGG",
	] {
		let file = copy.path().join("tests").join(name);
		fs::write(&file, b"harmless text").expect("add");
		let findings = scan(copy.path());
		assert!(
			findings
				.iter()
				.any(|f| f.starts_with(&format!("tests/{name}:"))),
			"{name} was not found: {findings:?}"
		);
		fs::remove_file(&file).expect("remove");
	}
}

#[test]
fn content_is_found_whatever_the_file_is_called() {
	let copy = tempfile::tempdir().expect("tempdir");
	copy_tree(&tree(), copy.path());
	let cases: &[(&str, &[u8])] = &[
		("a.txt", b"OggS\0\x02rest"),
		("b.txt", b"\x89PNG\r\n\x1a\n"),
		("c.txt", b"RIFF\0\0\0\0WAVEfmt "),
		("d.txt", b"PK\x03\x04rest"),
		("e.txt", b"\x7FELFrest"),
		("f.txt", b"MThd\0\0\0\x06"),
		("g.txt", b"\xFF\xD8\xFF\xE0rest"),
		("h.txt", b"GGUF\x03\0\0\0"),
		("i.txt", b"ID3\x03\0\0rest"),
	];
	for (name, bytes) in cases {
		let file = copy.path().join("tests").join(name);
		fs::write(&file, bytes).expect("add");
		let findings = scan(copy.path());
		assert!(
			findings
				.iter()
				.any(|f| f.starts_with(&format!("tests/{name}:")) && f.contains("by content")),
			"{name} was not found: {findings:?}"
		);
		fs::remove_file(&file).expect("remove");
	}
}

#[test]
fn a_file_over_one_mebibyte_is_found() {
	let copy = tempfile::tempdir().expect("tempdir");
	copy_tree(&tree(), copy.path());
	let file = copy.path().join("tests").join("big.txt");
	let handle = fs::File::create(&file).expect("create");
	handle.set_len(MAX_FILE_BYTES + 1).expect("sparse");
	drop(handle);
	let findings = scan(copy.path());
	assert!(
		findings.iter().any(|f| f == "tests/big.txt: over 1 MiB"),
		"{findings:?}"
	);
}

#[test]
fn a_logo_or_embedded_asset_reference_in_code_is_found() {
	let copy = tempfile::tempdir().expect("tempdir");
	copy_tree(&tree(), copy.path());
	let lib = copy.path().join("src").join("lib.rs");
	let original = fs::read_to_string(&lib).expect("lib");
	for (extra, expected) in [
		("// shows the Logo\n", "mentions a logo"),
		(
			"const A: &[u8] = include_bytes!(\"a.dat\");\n",
			"embeds a binary file",
		),
		(
			"const B: &str = include_str!(\"../secret.txt\");\n",
			"embeds a file outside i18n/",
		),
	] {
		fs::write(&lib, format!("{original}{extra}")).expect("mutate");
		let findings = scan(copy.path());
		assert!(
			findings
				.iter()
				.any(|f| f == &format!("src/lib.rs: {expected}")),
			"{expected}: {findings:?}"
		);
	}
	fs::write(
		&lib,
		format!("{original}const C: &str = include_str!(\"../i18n/en.toml\");\n"),
	)
	.expect("allowed");
	assert_eq!(
		scan(copy.path()),
		Vec::<String>::new(),
		"the catalogue embed is allowed"
	);
}

/// True when `word` appears as a whole word ("logo" but not "catalogo").
fn has_word(text: &str, word: &str) -> bool {
	text.match_indices(word).any(|(at, _)| {
		let before = text[..at].chars().next_back();
		let after = text[at + word.len()..].chars().next();
		!before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
	})
}

#[test]
fn whole_word_matching() {
	assert!(has_word("the logo is", "logo"));
	assert!(has_word("logo", "logo"));
	assert!(has_word("(logo)", "logo"));
	assert!(!has_word("catalogo", "logo"));
	assert!(!has_word("logos", "logo"));
}

#[test]
fn a_file_of_exactly_one_mebibyte_passes_and_a_hidden_target_folder_is_scanned() {
	let copy = tempfile::tempdir().expect("tempdir");
	copy_tree(&tree(), copy.path());
	let exact = copy.path().join("tests").join("exact.txt");
	fs::File::create(&exact)
		.and_then(|f| f.set_len(MAX_FILE_BYTES))
		.expect("sparse");
	assert_eq!(scan(copy.path()), Vec::<String>::new(), "1 MiB is allowed");
	fs::remove_file(&exact).expect("remove");

	// A song hidden in a folder called `target` or `.git` below the top level is still found.
	for folder in ["target", ".git"] {
		let nested = copy.path().join("tests").join(folder);
		fs::create_dir_all(&nested).expect("dir");
		fs::write(nested.join("x.ogg"), b"harmless text").expect("add");
		let findings = scan(copy.path());
		assert!(
			findings
				.iter()
				.any(|f| f == &format!("tests/{folder}/x.ogg: audio by extension")),
			"{folder}: {findings:?}"
		);
		fs::remove_dir_all(&nested).expect("remove");
	}
	// The top-level build output is not part of the tree.
	let build = copy.path().join("target");
	fs::create_dir_all(&build).expect("dir");
	fs::write(build.join("x.ogg"), b"harmless text").expect("add");
	assert_eq!(scan(copy.path()), Vec::<String>::new());
}
