//! The gallery check (`examples/gallery.rs --check`, EPIC-030 TASK-604) really finds what it is
//! meant to find: a component that is absent, and one that is named but draws nothing.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use reforgeon_app::ui::Gallery;
use slint::ComponentHandle;

#[path = "../examples/gallery.rs"]
#[allow(dead_code, reason = "the example's own main is not used here")]
mod gallery_example;

#[test]
fn gallery_check_passes_on_the_real_gallery_in_every_theme() {
	// `run` starts the headless backend itself, once, on this thread.
	gallery_example::run().expect("every named component is found and draws something");
}

#[test]
fn gallery_check_names_a_component_that_is_absent() {
	common::init();
	let g = Gallery::new().expect("gallery");
	g.show().expect("show");
	assert_eq!(
		gallery_example::missing(&g, &["Gallery primary", "No such component"]),
		vec!["No such component"]
	);
}

#[test]
fn gallery_check_names_a_component_that_is_named_but_draws_nothing() {
	common::init();
	let g = Gallery::new().expect("gallery");
	g.show().expect("show");
	assert_eq!(
		gallery_example::missing(&g, &["Gallery collapsed"]),
		vec!["Gallery collapsed"],
		"one of the two carriers of the name has no size: the name is not enough"
	);
	assert_eq!(
		gallery_example::missing(&g, &["Gallery large"]),
		Vec::<&str>::new()
	);
}
