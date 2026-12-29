# Choosing and checking indexes

Read the target’s tags, the table's primary index and the backend before editing.
Inspect the generated table page under Indexes and Relations when available.
Query (Rust) describes operations, not a guarantee for every backend. Keep a
separate unique primary key when adding a secondary lookup.

| Request | Declaration and check |
| --- | --- |
| One row or a group | Use unique for a single row. Preserve fields order for composite keys. Exact lookup is available on all seven backends. |
| Experience threshold | Group by class_id with order_by = ["min_exp"]. Use floor within that class and test equality and both ends. Global ordered lookup may cross classes. |
| Weighted rewards | Use kind = "weighted" with a required integer weight column. Verify positive weights, signed 64-bit totals and tickets in [0,total). Check project sum validators separately. |
| Exclude reward families | Use distinct_by = ["reward_group"] and choose_unique. Count eligible groups before drawing. Recompute the bound after each removal. |
| Active rows | Declare start/end, bounds and overlap explicitly. Compare both endpoints. The default is left_closed with overlap forbidden. |
| List membership, static subsets, back references | Use inverted, where, or reverse_field on the existing foreign key respectively. Treat player-dependent filtering separately. |

Only Rust supplies grouped boundaries, weighted draws, interval and inverted
queries, static filters and reverse helpers. Other backends retain ordinary
groups for weighted and order_by, and skip interval, inverted and nonempty
where indexes. TypeScript and Lua have exact lookups only. Ordered range upper
bounds are exclusive in Rust and standard C++, inclusive in Unreal C++, Java
and C#. Check the actual generated signatures before writing caller code.

For dense storage use one required integer unique key. Check max - min + 1
against both 4 times the visible row count and 16,777,216. Leave storage unset
for sparse IDs. Use prefix_sum for repeated draws from a stable pool when
the extra 8 bytes per table row per distinct prefix array are acceptable.
It does not accelerate dynamically filtered or without-replacement draws.

## Before changing an index

- Check each of fields, order_by and distinct_by for repeated columns. Do not
  repeat a group key in order_by. Other indexes can reuse the same columns.
  CF_META_DUPLICATE_FIELD_NAME can identify a repeated key field.
- Prefer by_id, by_class_level or by_pool. Renaming or reordering a key affects
  generated calls, primary_index, target_index and composite refs arguments.
  Check callers before making the change. Lua normalizes accessor names, so
  ByCode and bycode collide. Matching an index name to a column is allowed.
- Prefer required scalar keys across backends. Inspect resolved values after
  defaults. Lua rejects missing primary key components at export. A nil component
  skips the whole secondary key but keeps the row. Zero, false and an actual
  empty string remain keys. Two equal incomplete unique keys still fail export
  validation. Rust can use None for ordinary optional keys. Check other readers
  individually. An ungrouped interval has no random method.
- Check the source table and columns, FK, target table, unique index and its
  key fields under the same tags. Expanded documentation can show hidden or
  internal relations without making their helpers available.

For a missing method, check target visibility of the table, index and every
dependency, including sort, weight, distinct, filter and endpoint fields. For
a duplicate key inspect all key components and effective overrides. For a
missing row check target filtering and where before modifying data. Re-run
the project's dry run and verify a known hit, miss and boundary in the actual
reader. Report three stages separately: export or dry run, generated code
compilation or Lua module loading, and query results. For Lua test a missing
component, 0 and false. A successful dry run does not execute a reader.
Never change IDs or weaken validation merely to pass an example.

From the optional standard example directory, preview both schema renderers.
Remove --dry-run only when writing the output is intended. Compare
out/schema_docs/loot_pools.md and out/schema_docs_html/loot_pools.html.
Both should show by_family with distinct_by=reward_group and prefix_sum.

```sh
config-forge --project ConfigForge.toml --target schema_docs --dry-run
config-forge refs --project ConfigForge.toml --target client --table loot_pools --key 100 --key 2 --diagnostic-format json
```
