//! PS2 identification: `SYSTEM.CNF`, the serial, the region and the boot executable.
//!
//! Everything that is specific to this console in the disc crate lives here. It reads the disc
//! only through [`Iso9660`], the same container API that any other console uses.

mod game_id;
mod identity;
mod system_cnf;

pub use game_id::{GameId, GameIdError};
pub use identity::{BootExecutable, Identity, Media, Region};
pub use system_cnf::{SystemCnf, SystemCnfError, parse_system_cnf};

pub(crate) use system_cnf::parse_system_cnf_capped;

use crate::console::Console;
use crate::error::{DiscError, NotPs2Reason};
use crate::image::ImageFormat;
use crate::iso9660::check_extent;
use crate::title_id::{ConsoleId, TitleId};
use crate::volume::Iso9660;

/// What the volume of a PS2 disc says, before the facts about the image file.
struct Parsed {
	game_id: GameId,
	serial_raw: String,
	region: Region,
	disc_version: Option<String>,
	video_mode: Option<String>,
	boot_executable: BootExecutable,
	volume_id: String,
	media: Media,
}

/// Derives what the volume says: `SYSTEM.CNF`, then the boot executable named by it.
fn read_volume(volume: &Iso9660) -> Result<Parsed, DiscError> {
	let cnf_entry = volume
		.find("SYSTEM.CNF")?
		.filter(|e| !e.is_dir)
		.ok_or(DiscError::NotPs2Disc(NotPs2Reason::SystemCnfMissing))?;
	let cap = volume.limits().max_system_cnf_bytes;
	let bytes = volume.read_entry(&cnf_entry, u64::from(cap))?;
	let cnf = parse_system_cnf_capped(&bytes, usize::try_from(cap).unwrap_or(usize::MAX))?;
	let boot = volume
		.find(&cnf.boot_file)?
		.filter(|e| !e.is_dir)
		.ok_or(DiscError::NotPs2Disc(NotPs2Reason::BootExecutableMissing))?;
	check_extent(boot.extent, volume.logical_sectors())?;
	let prefix = cnf.boot_file.get(..4).unwrap_or_default();
	Ok(Parsed {
		region: Region::from_prefix(prefix),
		game_id: cnf.game_id,
		serial_raw: cnf.boot_file.clone(),
		disc_version: cnf.version,
		video_mode: cnf.video_mode,
		boot_executable: BootExecutable {
			name: cnf.boot_file,
			size_bytes: u64::from(boot.extent.len),
		},
		volume_id: volume.volume_id().to_owned(),
		media: if volume.logical_sectors() > identity::CD_MAX_SECTORS {
			Media::Dvd
		} else {
			Media::Cd
		},
	})
}

/// The identity of a PS2 disc: the volume facts plus the facts of the image file.
pub(crate) fn identify(
	volume: &Iso9660,
	image_format: ImageFormat,
	image_size_bytes: u64,
) -> Result<Identity, DiscError> {
	let p = read_volume(volume)?;
	Ok(Identity {
		game_id: p.game_id,
		serial_raw: p.serial_raw,
		region: p.region,
		disc_version: p.disc_version,
		video_mode: p.video_mode,
		boot_executable: p.boot_executable,
		volume_id: p.volume_id,
		media: p.media,
		image_format,
		image_size_bytes,
	})
}

/// The PS2 as a [`Console`].
///
/// A disc is a PS2 disc when its root has a `SYSTEM.CNF` with a `BOOT2` entry whose
/// file is in the root. Every other case is an error with the codes of SDD-010 section 7.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ps2Console;

impl Console for Ps2Console {
	fn id(&self) -> ConsoleId {
		ConsoleId::PS2
	}

	fn identify(&self, volume: &Iso9660) -> Result<TitleId, DiscError> {
		read_volume(volume).map(|p| TitleId::ps2(&p.game_id))
	}
}
