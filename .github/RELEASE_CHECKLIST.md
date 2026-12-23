# Release Checklist

> **Not in use yet.** Every crate is `publish = false` and no release has been
> cut. Changelog generation, binaries, SBOMs, provenance and crates.io
> publishing are not configured; see "Deferred" in
> [`CONTRIBUTING.md`](./CONTRIBUTING.md). The steps below are the intended
> process for the first tagged release.

## 1. Quality gate

```bash
./mk ci
```

It must pass on a clean working tree. It includes the supply-chain checks
(advisories, licences, bans, sources).

## 2. Changelog

Move the entries under `## Unreleased` in `CHANGELOG.md` to a new section,
`## X.Y.Z — YYYY-MM-DD`.

## 3. Version

Set `version` in `[workspace.package]` in the root `Cargo.toml`. Every
workspace crate inherits it; `smarts-evoliposuction` has its own manifest.

## 4. Commit, tag, push

```bash
git commit -am "chore: release vX.Y.Z"
git tag -s vX.Y.Z -m "Release vX.Y.Z"
git push origin main --follow-tags
```

## 5. CI

Wait for the required checks in [`CONTRIBUTING.md`](./CONTRIBUTING.md) on the
tagged commit, and for `./mk ci-release` in `.github/workflows/release.yml`.
`deploy.yml` publishes the apps to GitHub Pages on every push to `main` and
does not wait for CI, so confirm `ci.yml` is green before relying on the
published pages.

## 6. Release notes

Create a GitHub release for the tag with the matching `CHANGELOG.md` section
as its body, then restore an empty `## Unreleased` section.
