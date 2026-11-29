//! The console seam: what a console implementation gives the rest of the platform.

use crate::error::DiscError;
use crate::title_id::{ConsoleId, TitleId};
use crate::volume::Iso9660;

/// One console's way of recognising its discs.
///
/// An implementation receives the volume of the disc, a bounded reader over a
/// [`SectorSource`](crate::SectorSource): never a path, and nothing that depends on the host file
/// system. It must treat every byte it reads as hostile and must not panic.
pub trait Console: Send + Sync {
	/// The registered console that this implementation serves.
	fn id(&self) -> ConsoleId;

	/// Identifies the disc by its content. The console of the title is [`Console::id`].
	///
	/// # Errors
	///
	/// A [`DiscError`] when the disc is not a disc of this console, or is damaged. Which errors
	/// mean "not recognised" is decided by the registry (SDD-000 Q-3).
	fn identify(&self, volume: &Iso9660) -> Result<TitleId, DiscError>;
}
