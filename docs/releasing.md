# Releasing

The package version lives in `Cargo.toml`. The embedded asset URL prefix
(`__duck-fs_v<version>__/`) and tests read the version from Cargo at build time,
so bumping the version updates those automatically.

## 1. Bump the version

Run the bump script from the repository root:

```sh
scripts/bump-version.sh 1.0.1
```

It updates:

- `Cargo.toml`
- `Cargo.lock`
- `CHANGELOG.md` (adds a heading if missing)
- `README.md`
- `docs/linux-install.md`
- `scripts/install-linux.sh`
- `.github/workflows/release.yaml` (description example)

Review the diff and edit the generated `CHANGELOG.md` entry with the actual release notes.

## 2. Verify the build

```sh
cargo check --locked
cargo test --all
```

## 3. Commit, tag, and push

```sh
git add Cargo.toml Cargo.lock CHANGELOG.md README.md docs scripts .github
git commit -m "chore: release v1.0.1"
git tag v1.0.1
git push origin main
git push origin v1.0.1
```

Pushing a tag matching `v*.*.*` triggers `.github/workflows/release.yaml`, which:

- builds release binaries for Linux ARM64/ARMv7/ARM/x86_64 and macOS/Windows
- uploads archives to a GitHub Release
- publishes Docker images when `DOCKERHUB_TOKEN` is configured
- publishes the crate when `CRATES_IO_API_TOKEN` is configured

## Rebuilding an existing tag

If a tag was pushed before workflows were active or a release needs to be rebuilt,
run the Release workflow manually from `main`:

```sh
gh workflow run release.yaml --ref main -f tag=v1.0.0
```

Or use **GitHub → Actions → Release → Run workflow** and enter the existing tag.
