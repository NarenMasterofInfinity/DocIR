# Full-grid design and adversarial tests

An .xlsx worksheet can span [1,048,576 rows and 16,384 columns](https://support.microsoft.com/en-us/excel/excel-specifications-and-limits), from A1 to XFD1048576. That gives 17,179,869,184 possible positions. A single table can touch all four edges. Multiple sheets can represent a still larger logical table.

## Three different workloads

| Workload | Example | What must scale |
|---|---|---|
| Sparse extent | Four corner cells plus a full-width merged title on row 2 | Stored cells, intervals and objects |
| Dense data | 1,000,000 rows × 10,000 populated columns | Compressed and decoded bytes, actual cells and available scratch disk |
| Dense structure | One million tiny tables or millions of boundaries in a checkerboard | Number of regions, edges and exceptions |

At full extent a flat ownership mask with one byte per position costs 16 GiB. Even a single bit per position costs 2 GiB. Ten billion numeric values alone occupy about 74.5 GiB at eight bytes each, before XML, addresses or formatting. Never allocate by worksheet extent. A densely populated workbook still requires reading every stored cell for complete indexing. Offer a quick inventory, resumable indexing by sheet or staged block, and a final coverage report. Mark partial analysis explicitly. Do not extrapolate the small-workbook latency target to this regime.

## Physical execution

1. Read the package directory, relationships and declared dimensions as hints. Stream worksheet XML once for complete indexing. A first request for a distant cell may require decoding preceding XML. Efficient random access starts after indexing.
2. Pack cells into sparse two-dimensional tiles. Start benchmarks at 256 rows × 128 columns. Use row runs for sparse tiles, columnar typed buffers for dense tiles and byte limits for unusually large strings. Intern repeated styles and formulas. Flush partial tiles under memory pressure. No allocation for an empty tile. Store merged ranges, whole-axis formatting, validation and formula ranges as intervals or rectangles without expanding them.
3. Maintain both (sheet, tile_row, tile_col) and (sheet, tile_col, tile_row) indexes. Keep per-axis run summaries on disk. A narrow column query must avoid decoding unrelated columns across 16,384 fields. Benchmark both orientations. Use 64-bit checked counts, offsets and area arithmetic, including in the CLI and serializers.
4. Distinguish explicit source cells from inferred table slots. A missing observation inside a matrix may belong to a table. Describe it by a region and exceptions. Do not synthesize billions of blank cell records. Use rectangles, repeated span patterns and sparse exceptions, with local bitmaps only where economical.
5. Bound worker queues, tile cache, dictionary memory and active hypotheses by bytes. Spill to disk and expose resource limits. An over-budget import must yield a clearly incomplete artifact or fail cleanly. Checkpoint after durable writes. Resuming a deflated XML stream may require replaying it. Export edits by streaming affected parts, even when only a single cell changes.
6. Represent dependencies like SUM(A:A) as range edges. Index intersections for invalidation. Store repeated relative formulas as a pattern plus exceptions. Flag dynamic references that cannot be resolved. Never build a direct edge to each possible precedent.

## Detecting structure across both axes

**Tiles are units of storage only.** A table may begin in one tile, have a header 4,000 tiles away and end in another sheet.

- Build local change points from row runs and column runs. A cut has an extent along the other axis. A boundary at row 600 in A:F says nothing about G:XFD. A vertical cut can start or stop halfway down the sheet.
- Compute multiscale summaries of occupancy, style transitions, type distributions, repeated header paths, formula templates, key sequences and total references. Retain rare events such as a single unit change among thousands of identically styled columns.
- Pass open region edges, header scopes, merge anchors and sequence state across tiles. Reconcile neighboring edges in both directions, then compare distant fragments through indexed signatures and reference links. Revisit local decisions when later totals or captions contradict them. Never commit a boundary solely because a streaming buffer ended.
- Many identical fragments cause quadratic pair counts. Keep occurrence lists ordered by position and sheet, encode regular runs once and rank a bounded set of neighbors using alignment and explicit links. Preserve a group-level ambiguity when candidate limits prevent a unique answer. Measure candidate recall before scoring.
- Infer repeated periods along each axis, allowing inserted columns, missing periods, new measures and occasional different schemas. Represent repetition as a template with scoped overrides. Keep a unique source address for every occurrence. Same schema alone never proves continuation.
- Resolve reading order separately for each section. Support independent groups that cross other groups, such as calendar months and rolling four-week windows. Use multiple scoped membership edges where a tree cannot express both. Keep physical ownership unique.
- Across sheets, distinguish row append, column extension, independent replicas and separate versions. Check keys, order, units, periods and references. Represent row permutations with explicit mappings. Preserve duplicates and unmatched keys. Avoid silently joining on row position or a nonunique label.

For N stored cells, B decoded bytes, R runs and K candidates, target a streaming O(B + N) extraction pass before database indexing. Measure indexing separately. Keep ordinary candidate generation near O(R log R + K) with caps on postings scanned per query. These are design targets. Arbitrary irregular structure can require output proportional to N.

## Adversarial fixture catalog

Each generator emits a truth graph before workbook serialization. Store regular truth as ranges and functions of row and column. Verify boundaries, random interior probes, exceptions and aggregate counts without expanding the oracle into a dense grid.

| ID | Construction | Expected interpretation or failure signal |
|---|---|---|
| A | A1, XFD1, A1048576, XFD1048576 plus a merged heading on row 2 | No giant allocation or invented whole-sheet table. Preserve all anchors. |
| B | Same extent with explicit hierarchical axes, an outer frame and sparse measurements | One matrix with implicit missing observations. Distinguish from A. |
| C | 1,048,576 rows × 12 columns. Print headers every 257 rows, blank bands and running totals | One ledger with fragmented detail. Exclude repeated headers and subtotals. |
| D | 32 rows × 16,384 columns. Four identifier columns and 1,365 groups of 12 measures | One horizontal table. Resolve the last group through XFD. |
| E | 1,000,000 × 10,000 logical matrix with sparse values, then escalating density | Same axes at each density. Track bytes, throughput and disk high-water mark. |
| F | Left half changes table every 97 rows. Right half changes every 131. Bottom region changes orientation | Local cuts stop at their true edge. No global row segmentation. |
| G | A staircase of embedded child grids whose widths change per parent. Notes and unrelated tables occupy holes | Correct parentage and exclusions, with no duplicated detail. |
| H | Thousands of repeated 12-column blocks. Insert one audit column, omit one month and change currency once | Re-synchronize after drift. Preserve the isolated unit change. |
| I | Eight sheets in a 2 × 4 grid of row and column partitions. Shuffle rows, duplicate keys and repeat frozen identifiers | Reassemble only justified joins. Surface unmatched and ambiguous coordinates. |
| J | Same layout as I, but tabs represent scenario versions with overlapping periods | Separate versions and avoid double counting. |
| K | Millions of visually identical miniature forms with merged labels, the same keys and no gutters | Template plus occurrences. No all-pairs comparison. |
| L | Billion-slot sparse sheet with full-column formulas, hidden separators, styled blanks and distant chart sources | Range dependencies, explicit blanks and chart provenance without expansion. |
| M | Row groups by division and product. Columns by year, scenario and metric. Rolling windows overlap fiscal quarters | Recover both axis paths and crossing group memberships. |
| N | Blank rectangle surrounded by data. In one version it is missing data, in another a floating chart masks populated cells | Distinguish absence from occlusion. Preserve underlying cells. |
| O | Two byte-identical workbooks with contradictory human labels | Report ambiguity or a documented convention. No claim to infer unknowable intent. |

## Semantic stress test

Repeat the same twelve-column template across the sheet. A note on a distant tab changes the meaning of just one group from actuals to forecast. Give the group identical formatting, formulas and numeric distributions. Require discovery of the exception, precise scope and evidence citation. Move the note and change the affected group between runs. Test the converse too, where a dramatic style break leaves the meaning unchanged. Reuse templates for efficiency, but index prose and scope exceptions independently of layout detection.

## Test ladder and release checks

- **First milestone** — run A and B at full extent, D at full width, C at full height with sparse body, and scaled F and H. Include a value at XFD1048576 in restore and edit tests.
- **Routine CI** — use small but structurally equivalent versions with tile sizes 17 × 31, 64 × 64 and 256 × 128. Move boundaries one cell before, on and after a tile edge. Require equivalent canonical graphs across tile sizes, worker counts and ingestion order. Transpose where Excel dimensions permit.
- **Nightly** — run C and D densely, increase E by measured populated-cell count, and stress repeated structures and cross-sheet joins. Compare against a simple reference implementation on small sheets. Keep generated data out of version control.
- **Dedicated scale runs** — gate extreme dense generation by disk and time budgets. Benchmark synthetic cell streams separately from real zipped XLSX imports. A virtual matrix test cannot establish Excel compatibility or actual XML throughput.
- **Metrics** — report exact region membership, boundary displacement by axis, missed tiny tables, incorrect fragment joins, header-path accuracy, unclassified cells, candidate recall and unresolved rate. Break results down by width, height, density and template. Track peak RSS, temporary disk, bytes per stored cell, cells per second, first query latency and indexed row versus column query cost.
- **Token test** — request the final measure of the final group in D and the last record in C. Return only the relevant axis paths, source addresses, values and caveats. A giant schema must itself be searchable and paginated. Semantic reasoning calls share one workbook-wide budget even when there are millions of uncertain decisions.

## Mandatory LLM efficiency tests

- Instrument the model adapter. For a trivial sheet, a full cache hit and an empty workbook, require a fresh workbook-level decision on every successful import. Reject generic acknowledgments and fabricated references. Simulate outages and exhausted budgets and verify that only resumable progress survives.
- Scale from 10 to 10,000 identical schedules while holding distinct meanings constant. Compare input and output tokens, calls, cache reuse, latency and coverage. Expect model traffic to grow much more slowly than cell count. Repeat with unique exceptions to measure the real cost of added meaning.
- Change only a distant footnote on a warm run. Require the model to revisit affected conclusions. Check that unaffected regions reuse validated work. Score wrong answers, missed exceptions and incomplete runs alongside cost so early termination cannot look like an efficiency gain.
