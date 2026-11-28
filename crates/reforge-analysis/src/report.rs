//! Serialisation of [`Analysis`] to the `analysis.json` blocks of SDD-020
//! section 5.6, without the envelope fields (`schema_version`, `game_id`,
//! `generated_at`, `reforge_version`), which the caller adds.
//!
//! This is the only module that knows the JSON shape. Addresses and offsets
//! are `"0x%08x"` strings, sizes are integers, arrays keep the sorted order of
//! [`Analysis`], and `by_class` lists non-zero classes in enum order. Text
//! output follows the key order of the SDD; [`Analysis::to_json_value`] has the
//! same content with `serde_json`'s default (alphabetical) object order,
//! because the order-preserving feature needs a dependency outside the
//! allow-list.

use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::analysis::Analysis;
use crate::classify::InstructionClass;
use crate::elf::{SectionInfo, SegmentInfo};
use crate::iop::{IopModuleInfo, IopSource};
use crate::vu::{VuCandidate, VuConfidence};

fn hex32(v: u32) -> String {
	format!("0x{v:08x}")
}

fn hex64(v: u64) -> String {
	format!("0x{v:08x}")
}

/// Rounds to four decimals so the text is stable and short.
fn round4(v: f64) -> f64 {
	(v * 10_000.0).round() / 10_000.0
}

fn segment_flags(flags: u32) -> String {
	let mut s = String::with_capacity(3);
	s.push(if flags & 4 != 0 { 'r' } else { '-' });
	s.push(if flags & 2 != 0 { 'w' } else { '-' });
	s.push(if flags & 1 != 0 { 'x' } else { '-' });
	s
}

fn section_flags(flags: u32) -> String {
	let mut s = String::new();
	if flags & 1 != 0 {
		s.push('w');
	}
	if flags & 2 != 0 {
		s.push('a');
	}
	if flags & 4 != 0 {
		s.push('x');
	}
	s
}

fn section_type(t: u32) -> &'static str {
	match t {
		1 => "progbits",
		2 => "symtab",
		3 => "strtab",
		8 => "nobits",
		0x7000_0080 => "iopmod",
		_ => "other",
	}
}

#[derive(serde::Serialize)]
struct Report<'a> {
	input: InputOut<'a>,
	elf: ElfOut,
	segments: Vec<SegmentOut>,
	sections: Vec<SectionOut<'a>>,
	instruction_stats: StatsOut<'a>,
	syscall_stubs: StubsOut,
	iop_modules: Vec<ModuleOut<'a>>,
	vu_candidates: Vec<VuOut>,
	warnings: Vec<WarningOut<'a>>,
	limits_hit: &'a [String],
	evidence: EvidenceOut,
}

#[derive(serde::Serialize)]
struct InputOut<'a> {
	boot_name: &'a str,
	size_bytes: u64,
}

#[derive(serde::Serialize)]
struct ElfOut {
	class: u8,
	endian: &'static str,
	#[serde(rename = "type")]
	file_type: &'static str,
	machine: &'static str,
	flags: String,
	entry: String,
}

#[derive(serde::Serialize)]
struct SegmentOut {
	index: u32,
	vaddr: String,
	file_offset: String,
	file_size: u32,
	mem_size: u32,
	flags: String,
}

#[derive(serde::Serialize)]
struct SectionOut<'a> {
	name: &'a str,
	#[serde(rename = "type")]
	section_type: &'static str,
	addr: String,
	size: u32,
	flags: String,
}

/// Non-zero classes in enum order.
struct ByClass<'a>(&'a [u64; 22]);

impl Serialize for ByClass<'_> {
	fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		let present: Vec<_> = InstructionClass::ALL
			.iter()
			.zip(self.0.iter())
			.filter(|(_, n)| **n > 0)
			.collect();
		let mut map = serializer.serialize_map(Some(present.len()))?;
		for (class, n) in present {
			map.serialize_entry(class.name(), n)?;
		}
		map.end()
	}
}

#[derive(serde::Serialize)]
struct StatsOut<'a> {
	words_swept: u64,
	by_class: ByClass<'a>,
	unknown_share: f64,
	jump_link_words: u64,
	distinct_call_targets: u64,
	return_jumps: u64,
	other_register_jumps: u64,
	register_link_jumps: u64,
	syscall_words: u64,
}

#[derive(serde::Serialize)]
struct StubItemOut {
	address: String,
	number: i32,
}

#[derive(serde::Serialize)]
struct HistogramOut {
	number: i32,
	count: u64,
}

#[derive(serde::Serialize)]
struct StubsOut {
	count: u64,
	items: Vec<StubItemOut>,
	histogram: Vec<HistogramOut>,
	unmatched_syscall_words: u64,
}

#[derive(serde::Serialize)]
struct ModuleOut<'a> {
	source: &'static str,
	#[serde(skip_serializing_if = "Option::is_none")]
	offset: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	file: Option<&'a str>,
	name: &'a str,
	version: &'a str,
	size_bytes: u64,
	sha256: &'a str,
}

#[derive(serde::Serialize)]
struct VuOut {
	offset: String,
	length_bytes: u64,
	confidence: &'static str,
	score: f64,
}

#[derive(serde::Serialize)]
struct WarningOut<'a> {
	code: &'static str,
	message: &'static str,
	context: &'a str,
}

#[expect(
	clippy::struct_excessive_bools,
	reason = "mirrors the criteria of SDD-020 section 5.6"
)]
#[derive(serde::Serialize)]
struct CriteriaOut {
	elf_parsed: bool,
	has_executable_segment: bool,
	entry_in_executable_segment: bool,
	executable_type: bool,
	statistics_computed: bool,
}

#[derive(serde::Serialize)]
struct EvidenceOut {
	level: &'static str,
	criteria: CriteriaOut,
	satisfied: bool,
}

fn segment_out(s: &SegmentInfo) -> SegmentOut {
	SegmentOut {
		index: s.index,
		vaddr: hex32(s.vaddr),
		file_offset: hex32(s.file_offset),
		file_size: s.file_size,
		mem_size: s.mem_size,
		flags: segment_flags(s.flags),
	}
}

fn section_out(s: &SectionInfo) -> SectionOut<'_> {
	SectionOut {
		name: &s.name,
		section_type: section_type(s.section_type),
		addr: hex32(s.addr),
		size: s.size,
		flags: section_flags(s.flags),
	}
}

fn module_out(m: &IopModuleInfo) -> ModuleOut<'_> {
	let (source, offset, file) = match &m.source {
		IopSource::Embedded { offset } => ("embedded", Some(hex64(*offset)), None),
		IopSource::DiscFile { name } => ("disc-file", None, Some(name.as_str())),
		IopSource::Standalone => ("standalone", None, None),
	};
	ModuleOut {
		source,
		offset,
		file,
		name: &m.name,
		version: &m.version,
		size_bytes: m.size_bytes,
		sha256: &m.sha256,
	}
}

fn vu_out(c: &VuCandidate) -> VuOut {
	VuOut {
		offset: hex64(c.offset),
		length_bytes: c.length_bytes,
		confidence: match c.confidence {
			VuConfidence::Name => "name",
			VuConfidence::Heuristic => "heuristic",
		},
		score: round4(c.score),
	}
}

fn report(a: &Analysis) -> Report<'_> {
	let st = &a.instruction_stats;
	let c = a.evidence.criteria;
	Report {
		input: InputOut {
			boot_name: &a.input.boot_name,
			size_bytes: a.input.size_bytes,
		},
		elf: ElfOut {
			class: a.elf.class,
			endian: a.elf.endian,
			file_type: a.elf.file_type,
			machine: a.elf.machine,
			flags: hex32(a.elf.flags),
			entry: hex32(a.elf.entry),
		},
		segments: a.segments.iter().map(segment_out).collect(),
		sections: a.sections.iter().map(section_out).collect(),
		instruction_stats: StatsOut {
			words_swept: st.words_swept,
			by_class: ByClass(&st.by_class),
			unknown_share: round4(st.unknown_share()),
			jump_link_words: st.jump_link_words,
			distinct_call_targets: st.distinct_call_targets,
			return_jumps: st.return_jumps,
			other_register_jumps: st.other_register_jumps,
			register_link_jumps: st.register_link_jumps,
			syscall_words: st.syscall_words,
		},
		syscall_stubs: StubsOut {
			count: a.syscall_stubs.count,
			items: a
				.syscall_stubs
				.items
				.iter()
				.map(|s| StubItemOut {
					address: hex32(s.address),
					number: s.number,
				})
				.collect(),
			histogram: a
				.syscall_stubs
				.histogram
				.iter()
				.map(|&(number, count)| HistogramOut { number, count })
				.collect(),
			unmatched_syscall_words: a.syscall_stubs.unmatched_syscall_words,
		},
		iop_modules: a.iop_modules.iter().map(module_out).collect(),
		vu_candidates: a.vu_candidates.iter().map(vu_out).collect(),
		warnings: a
			.warnings
			.iter()
			.map(|w| WarningOut {
				code: w.code,
				message: w.message,
				context: &w.context,
			})
			.collect(),
		limits_hit: &a.limits_hit,
		evidence: EvidenceOut {
			level: a.evidence.level,
			criteria: CriteriaOut {
				elf_parsed: c.elf_parsed,
				has_executable_segment: c.has_executable_segment,
				entry_in_executable_segment: c.entry_in_executable_segment,
				executable_type: c.executable_type,
				statistics_computed: c.statistics_computed,
			},
			satisfied: a.evidence.satisfied,
		},
	}
}

impl Analysis {
	/// The analysis blocks as a JSON value (objects with alphabetical keys; see
	/// the module note). Serialising these closed structs cannot fail; the
	/// `Null` fallback exists only so the function has no panic path.
	#[must_use]
	pub fn to_json_value(&self) -> serde_json::Value {
		serde_json::to_value(report(self)).unwrap_or(serde_json::Value::Null)
	}

	/// The analysis blocks as indented JSON text in the key order of SDD-020
	/// section 5.6, without a trailing newline. Serialising these closed
	/// structs cannot fail; an empty string is the no-panic fallback.
	#[must_use]
	pub fn to_json_pretty(&self) -> String {
		serde_json::to_string_pretty(&report(self)).unwrap_or_default()
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::AtomicBool;

	use super::*;
	use crate::test_support::{ElfBuilder, asm, rich_fixture};
	use crate::{AnalysisInput, AnalysisLimits, ModuleFile, analyze_boot_executable};

	fn rich() -> Analysis {
		let f = rich_fixture();
		let module = [ModuleFile {
			name: f.module_name,
			bytes: &f.module,
		}];
		analyze_boot_executable(
			&AnalysisInput {
				boot_name: "BOOT.ELF",
				executable: &f.executable,
				modules: &module,
			},
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap()
	}

	#[test]
	fn top_level_keys_follow_the_sdd_order() {
		let text = rich().to_json_pretty();
		let keys = [
			"input",
			"elf",
			"segments",
			"sections",
			"instruction_stats",
			"syscall_stubs",
			"iop_modules",
			"vu_candidates",
			"warnings",
			"limits_hit",
			"evidence",
		];
		let mut last = 0;
		for k in keys {
			let at = text.find(&format!("\n  \"{k}\":")).unwrap();
			assert!(at > last, "{k} out of order");
			last = at;
		}
	}

	#[test]
	fn addresses_are_hex_strings_and_sizes_are_integers() {
		let v = rich().to_json_value();
		assert_eq!(v["elf"]["entry"], "0x00100000");
		assert_eq!(v["elf"]["flags"], "0x20924001");
		assert_eq!(v["elf"]["type"], "exec");
		assert_eq!(v["segments"][0]["vaddr"], "0x00100000");
		assert_eq!(v["segments"][0]["flags"], "r-x");
		assert_eq!(v["segments"][1]["flags"], "rw-");
		assert!(v["segments"][0]["file_size"].is_u64());
		assert!(v["input"]["size_bytes"].is_u64());
		assert_eq!(v["iop_modules"][0]["source"], "embedded");
		assert!(
			v["iop_modules"][0]["offset"]
				.as_str()
				.unwrap()
				.starts_with("0x")
		);
		assert_eq!(v["iop_modules"][1]["source"], "disc-file");
		assert_eq!(v["iop_modules"][1]["file"], "EXAMPLE.IRX");
		assert_eq!(v["iop_modules"][1]["sha256"].as_str().unwrap().len(), 64);
		assert_eq!(v["evidence"]["level"], "C2");
		assert_eq!(v["evidence"]["satisfied"], true);
	}

	#[test]
	fn by_class_lists_only_non_zero_classes_in_enum_order() {
		let b = ElfBuilder::new()
			.exec_segment(0x1000, &[asm::lw(2, 4, 0), asm::nop(), asm::syscall()])
			.build();
		let a = analyze_boot_executable(
			&AnalysisInput {
				boot_name: "B",
				executable: &b,
				modules: &[],
			},
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		let text = a.to_json_pretty();
		let nop = text.find("\"nop\": 1").unwrap();
		let load = text.find("\"load\": 1").unwrap();
		let sys = text.find("\"syscall\": 1").unwrap();
		assert!(nop < load && load < sys);
		assert!(!text.contains("\"store\""));
	}

	#[test]
	fn text_and_value_agree_and_output_is_deterministic() {
		let a = rich();
		let parsed: serde_json::Value = serde_json::from_str(&a.to_json_pretty()).unwrap();
		assert_eq!(parsed, a.to_json_value());
		assert_eq!(a.to_json_pretty(), rich().to_json_pretty());
	}

	#[test]
	fn rounding_is_to_four_decimals() {
		assert!((round4(1.0 / 3.0) - 0.3333).abs() < 1e-12);
		assert!((round4(0.0) - 0.0).abs() < f64::EPSILON);
	}

	#[test]
	fn flags_render_as_documented() {
		assert_eq!(segment_flags(7), "rwx");
		assert_eq!(segment_flags(0), "---");
		assert_eq!(section_flags(7), "wax");
		assert_eq!(section_flags(0), "");
		assert_eq!(section_type(0x7000_0080), "iopmod");
		assert_eq!(section_type(99), "other");
	}
}
