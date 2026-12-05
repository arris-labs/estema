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

Pin the source. When asked to prepare the candidate, move the release
notes into the version section, update Cargo.toml and Cargo.lock, and
verify the Python distribution takes its version from Cargo. Run the
[gate](../../../tools/check.sh), `cargo package --locked` and build both
wheel and sdist with `uv build`. Check that the artifacts contain the
intended source and metadata. Report the candidate SHA, versions,
verification and artifacts. Tagging, pushing and publishing require the
user's authorization and the repository's actual publication procedure.

`$ARGUMENTS`
