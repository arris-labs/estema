# 0004 Authored graph persistence

Accepted for Cycle 1 and implemented in the Rust runtime.

## Question

How can a consumer save an authored feature history and rebuild it in a
fresh runtime with its own evaluators?

## Decision

`AuthoredGraph<Id, Parameters, RefId>` is a versioned Serde record. Version 1
requires the numeric `version`, the `features` sequence in authored order,
and `suppressed`, a set serialized in ascending feature ID order. The
`rollback_marker` selects an inclusive prefix. In JSON, an absent or null
marker selects the head.

The feature entries preserve their caller IDs, evaluator keys, parameters,
submitted dependency lists, and named inputs. Each named input carries its
caller reference ID and recipe. The recipe retains its existing encoding
and omits the signature field when no measurement was captured. The consumer
chooses the enclosing document format and encodings of the generic values.
[Reference capture](0001-generated-reference.md) ·
[Signatures](0002-split-signature.md) · [Activation](0003-authored-activation.md)

`Runtime::authored_graph` exports accepted edits as soon as they are staged.
Export reads the authored state without dispatching callbacks or changing
committed results, revision, or dirty roots. The record contains authored
data only. Callbacks, kernel outputs, inventories, provenance, revisions,
dirty roots, and committed result visibility belong to the live runtime.

Serde handles record shape and generic payload decoding.
`Runtime::from_authored_graph` checks the decoded version before attempting
graph validation. For version 1 it validates the full dependency graph
before checking authored order. Both the reference producer and the role
source contribute edges, including for features outside the active prefix
or under suppression. The load then validates suppression and the marker
using the runtime's activation rules. Invalid data retains the original
`EditError` diagnosis inside `AuthoredGraphLoadError`. A successful load
starts at revision zero with all features dirty and empty result caches.
The caller supplies evaluator callbacks by their saved keys on rebuild.

## Worked fixture

The Rust JSON integration fixture saves authored order `[40, 10, 20, 30]`,
the pad's explicit dependency list `[10, 10]`, both signed and unsigned
named fillet inputs, suppression of 20 and 30, and marker 20. It loads the
record with owned reference IDs and recovers the same authored data.
Setting marker 40 leaves the remaining features inactive, yet a dependency
from 10 to 20 still produces the cycle diagnostic `[10, 20, 30]`.
[Rust fixture](../../tests/first_referenced_fillet.rs)

## Alternatives and consequences

A runtime snapshot would carry evaluator-specific results and couple
saved documents to a particular rebuild. Saving authored inputs lets a
consumer bind fresh callbacks and rebuild with its current evaluator
implementation. The first build therefore recomputes active features.
Existing in-memory constructors retain their trait bounds. Serde bounds
apply when encoding or decoding, and export clones the authored parameters
and reference IDs.
