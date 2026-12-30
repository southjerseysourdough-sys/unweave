# Security

Please [report a vulnerability privately](https://github.com/southjerseysourdough-sys/unweave/security/advisories/new), not in a public issue.
Say what you did, what happened, and which version you have. This is a volunteer project, so there's no promised response time,
but security reports come first.

The newest release is the one that gets fixes.

Worth knowing when you look:

- Song files are untrusted input. They're decoded by [symphonia](https://github.com/pdeljanov/Symphonia), in safe Rust.
- The only network request is the model download, over HTTPS from a fixed address. The file is checked against a SHA-256 that's
  built into the app before it's used.
- The interface can only call the commands in `src-tauri/src/commands.rs` and what `src-tauri/capabilities/default.json` lists.
- The Windows installer isn't code signed. Each release lists SHA-256 checksums.
