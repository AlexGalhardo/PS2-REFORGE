# FFI

- The default boundary to the engine is a child process with a documented command-line and event contract, not FFI. FFI needs an ADR that shows a process boundary is insufficient.
- If FFI is ever approved: generate bindings (`cxx`, `bindgen` or `cbindgen`) in one dedicated crate; no hand-written bindings scattered around.
- That crate is the only place `unsafe` may appear; each unsafe block has a `// SAFETY:` comment and a test.
- Validate everything crossing the boundary: lengths, UTF-8, null pointers, enum values, ownership. Never trust the foreign side.
- Define who allocates and who frees every buffer; document it next to the declaration.
- No panics across the boundary: catch them and return an error code.
- Add no FFI crate to the dependency list without maintainer approval (`dependencies.md`).
