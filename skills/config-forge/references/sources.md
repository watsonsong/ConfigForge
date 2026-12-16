# Editing sources

Follow imports to the table declaration. Check field types, defaults, indexes,
foreign keys, target filters and validators before choosing a value. Inspect
the configured data files, sheet names and mappings. Check all contributing
sources for duplicate keys and overrides.

Edit the authoritative CSV or XLSX for value changes. Preserve encoding, header
rows, formulas, unrelated sheets and text keys with leading zeros. For schema
changes update Meta and the affected source columns together. Check existing
project conventions for list delimiters and expanded structures.

Keep generated runtime files and code out of manual edits. Validate affected
client and server targets separately, since their visible fields can differ.
