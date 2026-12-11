# mathlib4_syntax_tree

Ground truth of Lean 4 syntax trees for Mathlib and its dependency packages (aesop, batteries, Cli,
importGraph, LeanSearchClient, plausible, proofwidgets, Qq), produced by Lean itself, together with the
evidence of how it was produced. Each run publishes its results as a GitHub Release.

## What is produced

For each `.lean` file, Lean parses the file and the syntax tree of every command is printed as an
S-expression (`lean/dump_tree.lean`):

    CMD <n> <s-expression>

One text file per source file is published; a package is complete only if every file produced at least one
`CMD` line (otherwise the run fails and nothing is released).

Versions are selected by `lean-toolchain` (currently `leanprover/lean4:v4.33.1`). The matching Mathlib commit
is resolved from the tag, and Mathlib's own `lean-toolchain` must agree. All dependency packages are built
completely (`.olean` files) before dumping, because missing `.olean` files break imports and produce broken trees.

## Release

Tag: `mathlib-<lean version>-<first 10 chars of the Mathlib commit>-syntax-tree-truth`
(an optional suffix allows re-publishing the same version).

| Asset | Content |
|---|---|
| `<package>.tar.zst` | The syntax trees of the package, one `<file>.lean.txt` per source file |
| `evidence.tar.zst` | One JSON file per package (shards merged, `files[]` sorted by path) |
| `*.sha256` | SHA-256 of the asset above |

## Evidence

Each JSON file of `evidence.tar.zst` contains:

- `result` (PASS/FAIL) and `counts` (total, ok, fail)
- `mathlib_dir.bytes`: size in bytes of the built Mathlib directory including all `.olean` files, i.e. the
  disk space needed to set up the environment for parsing
- `files[]`: per-file `status` and `parse_ns`
- `total_parse_ns`: sum of `parse_ns` over all files of the package

`parse_ns` is the time Lean needs to obtain the syntax trees of one file, in nanoseconds: one `lean --run`
invocation of `lean/dump_tree.lean`, from the source file to the syntax trees of all its commands. Lean's syntax
is extensible, so a file can only be parsed with the imported environment in place and its commands processed
in order; this is part of the cost of parsing in Lean and is therefore included.

## Limits

- Results apply to the Lean and Mathlib versions of the release they belong to.
