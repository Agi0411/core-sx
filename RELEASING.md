# Releasing a new version

1. Write the changes under a new `## X.Y.Z` heading at the top of `CHANGELOG.md` (it becomes the GitHub release notes).
2. Build and check the app (nothing is committed or pushed yet):
   ```bash
   ./core-sx-app/release.sh X.Y.Z
   open "target/release/bundle/dmg/"          # install it, try it
   ```
   The script sets the version everywhere (`package.json`, `tauri.conf.json`, the three `Cargo.toml`), runs the tests and builds the `.dmg`.
3. Publish when you are happy with it:
   ```bash
   ./core-sx-app/release.sh X.Y.Z --publish
   ```
   It shows the release notes and `git status`, asks once, then commits, tags `vX.Y.Z`, pushes and creates the GitHub release with the `.dmg` and its SHA-256.
   (`--dry-run` prints every step without doing anything; `--opus` builds with Opus support.)

Needs: `gh` ([cli.github.com](https://cli.github.com), `gh auth login` once), Rust, Node.
Code signing / notarisation is not set up; with an Apple Developer ID the Tauri bundler can sign and notarise (see the Tauri docs, `APPLE_*` variables).
