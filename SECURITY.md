# Security Policy

## Supported versions

The latest version of `ninjson` on crates.io receives security updates.

## Reporting a vulnerability

Do not open a public GitHub issue for a security problem.

Report it through GitHub private vulnerability reporting:

https://github.com/riya-amemiya/ninjson/security/advisories/new

If that form is unavailable, email riya-amemiya+github@tokidux.com.

Include a description of the issue, steps to reproduce, affected versions, and
a proof of concept when you have one.

Please wait for a maintainer response before any public disclosure.

## What to report

Report defects in this crate, including panics, a stack overflow, time or
memory that grows out of proportion on a crafted text, a text that `parse`
accepts although RFC 8259 refuses it, and output in which a string closes early
or adds a field, because the text that a caller passes in can come from someone
else.
