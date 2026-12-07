# Code dictionaries of the built-in dialects

Research for milestone M4 ([roadmap](../roadmap.md)), started 2026-12-07.
Status: **planned**. It answers one question per built-in dialect: which G and M
codes the control knows and what each does, with a document behind every
answer ([dialect specification](../spec/dialect.md), D-5.2).

## Why not nctab's profiles

nctab's profiles are where the built-in data starts (revision 1, source
`nctab`), not where it ends. They were written by hand without sources, they
are short (33 codes in `generic-iso`, 73 in `fanuc-mill`) and they disagree
with nctab's own state walk: the codes that change the state are not always in
the dictionary (`G91` in `fanuc-turn`, `G20`/`G21` and the drilling cycles in
`siemens-iso`). A missing code makes `unknown-code` warn on correct programs.

## Sources

| Identifier | Document | Use | Access |
|---|---|---|---|
| `iso-6983-1-2009` | ISO 6983-1:2009, Annex E | the base vocabulary of `generic-iso` | paid; not yet available to the project |
| `gost-20999-83` | GOST 20999-83, numerical control coding of control programs | `generic-iso` until ISO 6983-1 is available; it follows the 1982 edition of ISO 6983-1 | to be checked |
| `nist-rs274ngc-v3` | NIST, The NIST RS274NGC Interpreter, Version 3 (NISTIR 6556, 2000) | codes and their effects in the RS-274 family | public; a work of the US government |
| manufacturers' manuals | Haas mill operator's manual; Siemens SINUMERIK ISO dialects programming manual; Fanuc operator's manuals for milling and turning | the vendor dialects, each named down to the control and edition | Haas and Siemens public; Fanuc not public |

Rules for using them:

- Facts only: which code exists and what it does. Descriptions are nclex's own
  words; no text or table of a source is copied, and no paid document is kept
  in the repository.
- A code that two sources describe differently is recorded here with both, and
  the dialect follows the one for its control.
- LinuxCNC's documentation may confirm a behaviour; LinuxCNC is GPL-2.0 and
  nclex takes no code from it.

## Known questions

- **Fanuc lathes.** In the G code system A, `G90` is a turning cycle and
  incremental moves use the addresses `U` and `W`, not `G91`; revision 1 of
  `fanuc-turn` gives `G90`/`G91` the distance effects of 0.3. The fix may need
  a dialect field beyond codes (distance by address).
- **Codes with several effects.** `M30` stops the spindle and, on many
  controls, the coolant; revision 1 keeps 0.3's single effect.
- **Siemens in ISO mode.** Which ISO codes the ISO dialect mode accepts, and
  how its own cycles appear in it.

## Results

None yet. Each finished dialect gets a section here with its sources and the
codes that changed, and a new revision of its data file.
