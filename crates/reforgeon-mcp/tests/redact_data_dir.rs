//! Findings 11 and 12 of the security reviews of the output filter: the data folder is decided in
//! the same scan as the paths (the path that starts first decides), and a root is never a data
//! folder, in any of its forms. Every name and path is made up. The expected results of the
//! property test are built from the structure of the generated text, not by the filter.
#![expect(clippy::panic, reason = "test helpers outside #[test] functions")]

use proptest::prelude::*;
use reforgeon_mcp::{RedactContext, redact_value};
use serde_json::{Value, json};

fn run(input: &str, dir: &str) -> String {
	let ctx = RedactContext {
		data_dir: dir.into(),
		user: None,
		host: None,
	};
	match redact_value(json!(input), &ctx) {
		Value::String(s) => s,
		other => panic!("not a string: {other}"),
	}
}

#[test]
fn text_before_the_data_folder_that_makes_a_path_hides_it_all() {
	for dir in ["/srv/RF", "/data"] {
		// The folder starts with a separator, so each prefix ends without one: `..` and `/srv/RF`
		// make `../srv/RF`, `~` makes `~/srv/RF`, and `/` makes `//srv/RF`.
		for prefix in [
			"..",
			"~",
			"/",
			"\\",
			"/Backup (old)",
			"\\Backup (old)",
			"/a b",
			"D:\\old",
			"x:",
			"/Backup",
			"/x/..",
		] {
			let input = format!("{prefix}{dir}/Qsecret");
			let out = run(&input, dir);
			assert_eq!(out, "<path>", "{dir:?} {prefix:?}");
		}
	}
	for dir in [r"C:\Data\RF", "C:/Data/RF"] {
		for prefix in [
			"../",
			"..\\",
			"~/",
			"//",
			"\\\\",
			"/Backup (old)/",
			"E:\\old\\",
		] {
			for sep in ["\\", "/"] {
				let out = run(&format!("{prefix}{dir}{sep}Qsecret"), dir);
				assert_eq!(out, "<path>", "{dir:?} {prefix:?}");
			}
		}
	}
}

#[test]
fn a_dot_or_a_colon_before_the_data_folder_belongs_to_the_same_path() {
	assert_eq!(run("./srv/RF/Qsecret", "/srv/RF"), ".<path>");
	assert_eq!(run(":/srv/RF/Qsecret", "/srv/RF"), ":<path>");
	assert_eq!(run("-I/srv/RF/Qsecret", "/srv/RF"), "-I<path>");
	assert_eq!(run(r"-IC:\Data\RF\Qsecret", r"C:\Data\RF"), "-I<path>");
	assert_eq!(run(r":C:\Data\RF\Qsecret", r"C:\Data\RF"), ":<path>");
	assert_eq!(run("~C:/Data/RF/Qsecret", "C:/Data/RF"), "~<path>");
	assert_eq!(run("a-/srv/RF/Qsecret", "/srv/RF"), "a-<path>");
}

#[test]
fn a_clean_start_still_gets_the_relative_form() {
	for (input, dir, expected) in [
		("see /srv/RF/games/X", "/srv/RF", "see games/X"),
		("(/srv/RF/games/X", "/srv/RF", "(games/X"),
		("x=/srv/RF/games/X", "/srv/RF", "x=games/X"),
		(r"see C:\Data\RF\games\X", r"C:\Data\RF", r"see games\X"),
		("see C:/Data/RF/games/X", r"C:\Data\RF", "see games/X"),
		(r"see c:\DATA\rf\games\X", "C:/Data/RF", r"see games\X"),
		("/srv/RF", "/srv/RF", "."),
		("/srv/RF/", "/srv/RF", "."),
		("see /srv/RF", "/srv/RF", "see ."),
		("/srv/RF/My Games/x", "/srv/RF", "My Games/x"),
		("/srv/RF/.hidden/x", "/srv/RF", ".hidden/x"),
		("/srv/RF/a/b: denied", "/srv/RF", "a/b: denied"),
		(r#"open "/srv/RF/a/b""#, "/srv/RF", r#"open "a/b""#),
		(r#"open "/srv/RF""#, "/srv/RF", r#"open ".""#),
	] {
		assert_eq!(run(input, dir), expected, "{input}");
	}
}

#[test]
fn what_follows_the_data_folder_must_be_a_plain_relative_path() {
	for input in [
		"/srv/RF/.",
		"/srv/RF/./x",
		"/srv/RF/..",
		"/srv/RF/../x",
		"/srv/RF//x",
		"/srv/RF/a//b",
		"/srv/RF/a/",
		"/srv/RF/a: b",
		"/srv/RF/a:b",
		"/srv/RF/a\"b",
		"/srv/RF/a'b",
		"/srv/RF/a and /home/b/c",
		"/srv/RF/a and C:\\x",
		"/srv/RF/a ~/b",
		"/srv/RF/a ../b",
		"/srv/RF/a and /srv/RF/b",
		"/srv/RF backup/x",
		"/srv/RF: x",
		"/srv/RF'x/y",
	] {
		assert_eq!(run(input, "/srv/RF"), "<path>", "{input}");
	}
	assert_eq!(run("/srv/RF/a and more", "/srv/RF"), "a and more");
}

#[test]
fn two_data_folders_in_one_string_hide_all_of_it() {
	assert_eq!(run("/srv/RF/a and /srv/RF/b", "/srv/RF"), "<path>");
	assert_eq!(run(r"C:\Data\RF\a C:\Data\RF\b", r"C:\Data\RF"), "<path>");
	assert_eq!(
		run(r"see C:\Data\RF\a and then C:\Other\b", r"C:\Data\RF"),
		"see <path>"
	);
}

#[test]
fn a_data_folder_inside_another_path_is_never_replaced() {
	for (input, dir) in [
		("/home/a/srv/RF/x", "/srv/RF"),
		(r"D:\C:\Data\RF\x", r"C:\Data\RF"),
		("/x/C:/Data/RF/y", "C:/Data/RF"),
		("/Backup/srv/RF", "/srv/RF"),
	] {
		assert_eq!(run(input, dir), "<path>", "{input}");
	}
}

#[test]
fn a_prefix_on_one_side_only_hides_the_path() {
	for (input, dir) in [
		(r"\\?\C:\Data\RF\Qx", r"C:\Data\RF"),
		(r"\\.\C:\Data\RF\Qx", r"C:\Data\RF"),
		(r"\??\C:\Data\RF\Qx", r"C:\Data\RF"),
		(r"C:\Data\RF\Qx", r"\\?\C:\Data\RF"),
		(r"C:\Data\RF\Qx", r"\\.\C:\Data\RF"),
		(r"C:\Data\RF\Qx", r"\??\C:\Data\RF"),
		(r"\\srv\share\Data\Qx", r"\\?\UNC\srv\share\Data"),
		(r"\\?\UNC\srv\share\Data\Qx", r"\\srv\share\Data"),
		(r"\\?\C:\Data\RF\Qx", r"\\.\C:\Data\RF"),
		(r"\\?\C:\Data\RF\Qx", r"\??\C:\Data\RF"),
	] {
		assert_eq!(run(input, dir), "<path>", "{input} with {dir}");
	}
}

#[test]
fn a_normal_folder_just_below_each_root_is_a_data_folder() {
	for (dir, input, expected) in [
		(r"C:\Data", r"C:\Data\g\x", r"g\x"),
		(r"c:\data", r"C:\DATA\g\x", r"g\x"),
		("C:/Data", r"C:\Data\g/x", r"g/x"),
		("/srv", "/srv/g/x", "g/x"),
		("/data", "/data/g/x", "g/x"),
		(r"\\?\C:\Data", r"\\?\C:\Data\g\x", r"g\x"),
		("//?/C:/Data", "//?/C:/Data/g/x", "g/x"),
		(r"\\.\C:\Data", r"\\.\C:\Data\g\x", r"g\x"),
		(r"\??\C:\Data", r"\??\C:\Data\g\x", r"g\x"),
		(
			r"\\?\Volume{1234-5678}\Data",
			r"\\?\Volume{1234-5678}\Data\g\x",
			r"g\x",
		),
		(r"\\srv\share\Data", r"\\srv\share\Data\g\x", r"g\x"),
		(
			r"\\?\UNC\srv\share\Data",
			r"\\?\UNC\srv\share\Data\g\x",
			r"g\x",
		),
		(
			r"//?/UNC/srv/share/Data",
			r"\\?\UNC\srv\share\Data\g\x",
			r"g\x",
		),
	] {
		assert_eq!(run(input, dir), expected, "{input} with {dir}");
	}
}

#[test]
fn a_root_is_never_a_data_folder_in_any_of_its_forms() {
	let roots = [
		r"\\?\C:\",
		"//?/C:/",
		r"\\.\C:\",
		r"\??\C:\",
		r"\\?\C:",
		r"\\?\Volume{1234-5678}\",
		r"\\?\Volume{1234-5678}",
		r"\\srv\share",
		r"\\srv\share\",
		r"\\?\UNC\srv\share",
		r"\\?\UNC\srv\share\",
		r"\\?\UNC\srv",
		r"\\.\PhysicalDrive0",
		r"\\.\COM1\",
		"C:\\",
		"C:/",
		"C:",
		"/",
		"\\",
		"//",
		"///",
		"",
		r"\\?\",
		r"\\",
	];
	for dir in roots {
		let trimmed = dir.trim_end_matches(['/', '\\']);
		if !trimmed.is_empty() {
			for input in [
				format!("{trimmed}\\Qsecret"),
				format!("{trimmed}/Qsecret"),
				format!("{trimmed}\\g\\Qsecret"),
			] {
				assert_eq!(run(&input, dir), "<path>", "{dir:?}: {input}");
			}
		}
		for input in [
			r"C:\x\y",
			"/home/x/y",
			r"\Users\x",
			r"D:\q",
			r"\\?\C:\x\y",
			r"\??\C:\x\y",
		] {
			let out = run(input, dir);
			assert_eq!(out, "<path>", "{dir:?}: {input}");
		}
	}
}

#[test]
fn a_folder_that_is_not_a_clean_absolute_folder_is_never_used() {
	for dir in [
		r"C:\Data\..",
		r"C:\Data\..\RF",
		r"C:\Data\.\RF",
		"/srv/./RF",
		"/srv/..",
		"/srv//RF",
		r"Data\RF",
		"~/RF",
		"RF",
		".",
		"..",
		r"C:Data\RF",
		r"\\?\C:\Data\..",
		r"\\?\UNC\srv\share\..\x",
		"./srv/RF",
		r"\\srv\\share\RF",
	] {
		let rooted = dir.starts_with(['/', '\\'])
			|| (dir.chars().nth(1) == Some(':')
				&& dir.chars().nth(2).is_some_and(|c| c == '/' || c == '\\'));
		let mut inputs = vec![
			r"C:\Data\RF\Qsecret".to_owned(),
			"/srv/RF/Qsecret".to_owned(),
		];
		if rooted {
			inputs.push(format!("{dir}/Qsecret"));
		}
		for input in inputs {
			let out = run(&input, dir);
			assert!(!out.contains("Qsecret"), "{dir:?}: {input} -> {out}");
		}
	}
}

// ---- the property test: the expected text comes from the structure of the input ----

#[derive(Debug, Clone)]
struct Folder {
	text: &'static str,
}

fn folder() -> impl Strategy<Value = Folder> {
	prop_oneof![
		Just(Folder {
			text: r"C:\Data\RF",
		}),
		Just(Folder { text: "C:/Data/RF" }),
		Just(Folder { text: "/srv/RF" }),
		Just(Folder { text: "/data" }),
		Just(Folder {
			text: r"\\srv\share\RF",
		}),
		Just(Folder {
			text: r"\\?\C:\Data\RF",
		}),
		Just(Folder {
			text: "//?/C:/Data/RF",
		}),
		Just(Folder {
			text: r"\\?\UNC\srv\share\RF",
		}),
		Just(Folder {
			text: r"\\?\Volume{1234}\RF",
		}),
	]
}

/// What stands before the folder: the visible part of it, and whether it makes a path (which then
/// hides the folder and everything after it, the prefix itself too).
fn before() -> impl Strategy<Value = (&'static str, &'static str, bool)> {
	// (text, the part of it that stays visible, whether the folder is hidden with it)
	prop_oneof![
		Just(("", "", false)),
		Just(("see ", "see ", false)),
		Just(("x=", "x=", false)),
		Just(("(", "(", false)),
		Just(("../", "", true)),
		Just(("..\\", "", true)),
		Just(("~/", "", true)),
		Just(("//", "", true)),
		Just(("\\\\", "", true)),
		Just(("/Backup (old)/", "", true)),
		Just(("see E:\\old\\", "see ", true)),
		Just(("-I", "-I", true)),
		Just(("-L", "-L", true)),
		Just(("./", ".", true)),
		Just((":", ":", true)),
		Just(("see x:/", "see ", true)),
	]
}

fn component() -> impl Strategy<Value = String> {
	"[A-Za-z0-9]([A-Za-z0-9 _.-]{0,5}[A-Za-z0-9])?"
}

fn secret() -> impl Strategy<Value = String> {
	"Q[0-9]{5}"
}

/// What follows the folder: the text, whether it stays visible as a plain relative path, and the
/// secrets it holds when it is hidden.
fn after(sep: &'static str) -> impl Strategy<Value = (String, Option<String>, Vec<String>)> {
	let plain = proptest::collection::vec(component(), 1..4).prop_map(move |parts| {
		let rest = parts.join(sep);
		(format!("{sep}{rest}"), Some(rest), Vec::new())
	});
	let dot = Just((String::new(), Some(".".to_owned()), Vec::new()));
	let dot_sep = Just((sep.to_owned(), Some(".".to_owned()), Vec::new()));
	let hidden = (secret(), secret(), 0..8usize).prop_map(move |(a, b, kind)| {
		let text = match kind {
			0 => format!("{sep}{a}{sep}..{sep}{b}"),
			1 => format!("{sep}{a}: {b}"),
			2 => format!("{sep}{a} /{b}/{a}"),
			3 => format!("{sep}{sep}{a}"),
			4 => format!("{sep}{a}{sep}"),
			5 => format!("{sep}{a}\"{b}"),
			6 => format!("{sep}{a} C:\\{b}"),
			_ => format!(" {a}{sep}{b}"),
		};
		(text, None, vec![a, b])
	});
	prop_oneof![plain, dot, dot_sep, hidden]
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(600))]

	#[test]
	fn the_result_follows_from_the_structure_of_the_text(
		folder in folder(),
		(prefix, visible, swallowed) in before(),
		(rest, relative, secrets) in prop_oneof![after("\\"), after("/")],
		upper in proptest::bool::ANY,
	) {
		// A single-separator folder that stands alone is not a path by the start rules.
		prop_assume!(!(folder.text == "/data" && rest.is_empty()));
		let dir_text = if upper { folder.text.to_uppercase() } else { folder.text.to_owned() };
		let input = format!("{prefix}{dir_text}{rest}");
		let out = run(&input, folder.text);
		let expected = match (swallowed, relative) {
			(false, Some(relative)) => format!("{visible}{relative}"),
			_ => format!("{visible}<path>"),
		};
		prop_assert_eq!(&out, &expected, "input {:?}", input);
		for secret in &secrets {
			prop_assert!(!out.contains(secret.as_str()), "{} left in {}", secret, out);
		}
	}
}
