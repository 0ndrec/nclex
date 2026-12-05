# Security Policy

## Supported versions

Only the latest release on [crates.io](https://crates.io/crates/nclex) receives
security fixes. From 1.0, the latest minor version of the previous major version
does too, for six months after the new major version.

## Reporting a vulnerability

Please **do not** open a public issue. Report privately via
[GitHub Security Advisories](https://github.com/0ndrec/nclex/security/advisories/new).

Include a description, the affected version, and an input that reproduces the
problem (a minimal NC program, or the bytes as a hex dump). You should receive an
acknowledgement within 7 days. Once a fix is released, the advisory is published,
a [RustSec](https://rustsec.org/) advisory is filed, and the reporter is credited
unless they prefer to stay anonymous.

## Scope

nclex reads programs that are later run on real machine tools, often from
untrusted sources. Security-relevant bugs include:

- a panic, an infinite loop, or memory or time use far out of proportion to the
  input size (denial of service);
- output that differs from the input when the documentation promises it is
  unchanged (losslessness, goal G1);
- a numeric value that differs from the written one (goal G3);
- any unsoundness, should `unsafe` code ever be added.
