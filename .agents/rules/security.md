# Security

- Treat every disc, imported file, mod, plugin, engine output and generated executable as untrusted.
- Defend against malformed ISO/CHD/ELF, integer overflow, out-of-bounds access, path traversal, symlinks, archive bombs, DLL hijacking, command injection and resource exhaustion. Every parser has size, depth, time and memory limits.
- Paths from external data are canonicalised and confined to their root before use; never build a shell command from external strings; pass arguments as a list.
- Child processes run in a dedicated working directory with limits and cancellation; no administrator rights, no system-wide installs.
- Downloads are pinned and verified by SHA-256 before use; temporary directories are private and cleaned up.
- No telemetry. Diagnostic bundles are local and contain no game content, generated code or secrets.
- No secret, token or credential in code, logs, prompts, docs or MCP responses.
- Nothing from `games/` or other user files goes to an external service without explicit maintainer authorisation.
- Network access is off unless needed and allowed by config; patch lookup is opt-in per game because it sends the serial and executable CRC.
- A security finding gets a regression test. Vulnerability reports follow `SECURITY.md`.
- Pinned third-party GitHub Actions use full commit SHAs and least-privilege permissions.
