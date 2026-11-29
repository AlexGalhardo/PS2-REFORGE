//! `Core::patches`: the entry to the patch store of EPIC-011.

use crate::core::Core;
use crate::patches::PatchesApi;

impl Core {
	/// The patch operations (storage, status, enabled set, export, lookup rules).
	#[must_use]
	pub fn patches(&self) -> PatchesApi<'_> {
		PatchesApi {
			services: &self.services,
		}
	}
}
