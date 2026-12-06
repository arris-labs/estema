---
name: release
description: Prepare and verify an Estema Rust and Python release candidate from the consumer-visible changelog.
disable-model-invocation: true
argument-hint: <version, optional>
---

# /release

Read Unreleased in the changelog and identify consumer-visible API and
record compatibility changes. Propose a version using Cargo's
pre-1.0 compatibility conventions, or use the requested version and
surface any conflict before preparing artifacts.

## Prepare the candidate

Pin the source. Move the release notes into the version section, update
Cargo.toml and Cargo.lock, and
verify the Python distribution takes its version from Cargo. Run the
[gate](../../../tools/check.sh), `cargo package --locked` and build both
wheel and sdist with `uv build`. Check that the artifacts contain the
intended source and metadata. Report the candidate SHA, versions,
verification and artifacts.

## Start the release

Once the user authorizes the release, check the candidate commit, its
version section in `CHANGELOG.md`, the workflow on `main`, and whether
the tag or either registry version already exists.

1. For a new release, pin an annotated `v<version>` tag to the verified
   candidate and push the candidate and tag. The tag starts the
   [Release workflow](../../../.github/workflows/release.yml).
2. For an existing tag, dispatch the workflow from `main` with that
   tag and select only the registries still pending. For example, to
   retry crates.io for `v0.2.0`:

   ```sh
   gh workflow run release.yml --ref main \
     -f tag=v0.2.0 -f publish_crates=true -f publish_pypi=false
   ```

3. Check that verification passed and share the Actions run link. The
   maintainer uses **Review deployments** to approve each pending registry
   job. Publish through those jobs. Local Cargo and Python builds are
   for verification. The jobs use short-lived Trusted Publishing
   credentials and require no GitHub registry secrets. See the
   [Git rules](../../rules/git.md) for registry setup.
4. After approval, follow the jobs to completion and verify the version
   on each requested registry. Report the tag, run and registry links.
   If a job fails, diagnose it and retry only the registry still pending
   from the same tag. A GitHub Release is a separate step. When requested,
   set its title to the exact tag (for example, `v0.2.0`) and use the
   version's changelog section as its release notes.

`$ARGUMENTS`
