# docIR | Reversible Excel IR in Rust

## Decision

Build a Rust library and CLI with a self-contained, versioned .docir file. Keep three distinct representations inside it.

1. **Source and edits** preserve the exact workbook and record intentional changes.
2. **Physical index** makes the workbook queryable by sheet, address, object and relationship.
3. **Semantic graph** describes what the content means, with evidence and correctable uncertainty.

**Every Excel-to-IR conversion requires an LLM.** The physical index and structural proposals are internal stages. Every import, including a simple sheet or an exact repeat, needs a fresh, validated workbook-level LLM decision. A cache hit can shorten this review but cannot bypass it. Reading an existing IR and restoring Excel are deterministic operations. Rust indexes evidence, answers targeted questions and verifies claims. A reasoning model proposes what the workbook describes, identifies the unit of each record and revises the graph as evidence arrives. Structural detection is one evidence source. A confident geometric prediction can still be semantically wrong.

Generate small text views from the graph on demand. The text view is disposable. Only the complete IR carries a round-trip guarantee.

Start with unencrypted .xlsx. Add .xlsm preservation next, without running VBA. Treat .xls, .xlsb and encrypted workbooks as separate importer projects. Identify them by content and report unsupported inputs explicitly. Never silently convert through another format.

Design for full height and width together from day one. [Full-grid design and adversarial tests](FULL_GRID.md) specifies the storage, detection and evaluation requirements for every milestone.

## Contracts

| Operation | Required behavior |
|---|---|
| Import and restore | Return byte-identical input from the IR alone, even after moving the IR to another machine. |
| Correct a boundary, label or reading order | Update annotations only. Restored Excel bytes remain identical. |
| Edit supported values | Export a working workbook with an auditable change list. Preserve unrelated parts and unknown XML. |
| Construct from scratch | Build a new workbook from supported physical records. Report missing features before writing. Start with a small, explicitly tested subset. |
| Encounter an unrecognized extension | Inventory its part, relationships, size and preservation status. Retain the bytes. Never claim semantic understanding. |
| Cannot decide a region | Return alternatives or an unresolved region with addresses. Never discard the underlying content. |

The distinction between exact restoration, edited export and new construction matters. Restoring a stored workbook tests preservation only. A separate test must regenerate a supported workbook with the original bytes unavailable.

## 1. Storage and source of truth

Use SQLite as a single-file container via rusqlite. Store source bytes in ordered chunks to enable streaming. Avoid a second copy of images and other large binary parts. Index entries refer to the original archive. Provide JSON exports for inspection and interchange, with explicit completeness flags.

| Logical records | Contents |
|---|---|
| manifest, source_chunks | Schema version, source digest, format, parser and detector versions, limits, status |
| parts, relationships | Package paths, content types, targets, internal/external flag, parse status, source locators |
| sheets, axis_runs, merges | Stable sheet IDs, tab order, visibility, row and column dimensions, grouping, hidden status, merged spans |
| cell_blocks, strings, styles | Sparse typed cells in compressed two-dimensional tiles with row and column indexes, interned strings and style references |
| objects, anchors, references | Drawings, charts, native tables, pivots, comments, names, links and their sources |
| regions, spans, edges, hypotheses | Geometry, roles, order, competing interpretations, scores, evidence and provenance |
| revisions, edits, overrides | Base digest, target, expected prior value, typed replacement, annotation corrections and invalidation state |

Use zero-based half-open coordinates internally and sheet-qualified A1 in the public API. Keep absent cells, styled blanks, empty strings, formulas returning empty text, zero and errors distinct. Retain raw numeric spelling, date system, number formats, rich text, formula expressions, shared/array membership and cached results separately. Mark missing and potentially stale results. Preserve filter, print, view, validation, conditional formatting and protection metadata even where interpretation is partial.

Read package relationships instead of assuming filenames. See [Microsoft’s SpreadsheetML structure guide](https://learn.microsoft.com/en-us/office/open-xml/spreadsheet/structure-of-a-spreadsheetml-document) and [PivotTable parts and caches](https://learn.microsoft.com/en-us/office/open-xml/spreadsheet/working-with-pivottables).

Imported facts are immutable. Effective cells are base records plus validated edits. Derived structures carry a revision ID. Invalidate affected regions, references and summaries after edits, falling back to a sheet or workbook rebuild when dependencies are uncertain. Store human overrides separately and flag conflicts on reanalysis.

## 2. Semantic model

A region is a union of spans, optionally with holes. A bounding box accelerates lookup but never defines membership. Each populated cell has one primary leaf assignment or an explicit unresolved assignment. Ancestors aggregate children. Shared captions and headers use references. Floating objects have their own spatial layer, so a chart covering cells never consumes them.

- Node kinds include section, table, fragment, header, record group, subtotal, key-value form, paragraph, title, note, chart, drawing, image, unknown object and unresolved content.
- Edges include contains, continues, labels, applies_to, summarizes, sourced_from, next_in_reading_order and overlaps. Containment must be acyclic. Reading order can be partial.
- Separate physical fragments from logical tables. Model row and column header hierarchies independently, using scoped graphs for overlapping groups. Map measure cells to both paths and any applicable unit. Support records down rows, across columns, both axes or unknown. A nested table owns its own cells inside a parent group. A subtotal is excluded from default detail queries.
- Preserve paragraph text runs and line breaks with source addresses or shape IDs. Group adjacent lines by alignment, wrapping, punctuation, indentation and available width. Keep a prose column inside a table when repeated row structure supports it. Keep comments distinct from visible text.
- For charts capture sheet or chartsheet, anchor and offsets, type per series, title, axes, legend, series formulas, categories, cached points and resolved ranges where possible. A chart can reference multiple tables. Keep unresolved names, external links and embedded assets. A picture of a table remains an image unless a separate OCR pass is enabled.

Example semantic projection for a sheet called Sales, with a note beside the gap and a separate table touching the right edge:

```json
{
  "sheet": "Sales",
  "regions": [
    {"id":"t1","kind":"table","axis":"rows","children":["f1","f2"]},
    {"id":"f1","kind":"fragment","header":["B3:G4"],"detail":["B5:G12"]},
    {"id":"f2","kind":"fragment","detail":["B16:G23"],"total":["B24:G24"]},
    {"id":"p1","kind":"paragraph","spans":["B14:G14"]},
    {"id":"t2","kind":"table","header":["H3:K3"],"detail":["H4:K10"]}
  ],
  "edges":[["f2","continues","f1"],["p1","applies_to","t1"]],
  "decisions":[{"target":"f2","choice":"continue","alternative":"split",
    "evidence":["same field types","matching relative formulas","combined total"]}]
}
```

A query for t1 returns 16 detail rows, excluding the note, total and neighboring table. Each returned value can be traced to a source cell. This is a golden test for the first prototype.

## 3. Detecting boundaries and internal structure

### Reasoning loop

The stages below can repeat. Start semantic reasoning as soon as a workbook inventory is available, before fixing any regions. The same reasoning session can perform several decisions in one call.

1. **Orient.** Read tab names, distinctive labels, legends, titles, representative formulas and text snippets across the workbook. Propose likely document roles, terminology, units and alternate interpretations. Include regions for which the structural detector found no table. Treat these as hypotheses with limited scope.
2. **Ask what one observation means.** For each distinct pattern, identify the entity, period, scenario, measure, unit and likely key where applicable. Consider forms, instructions, calculations and other non-tabular content. Ask which combinations can be aggregated safely. A rectangular range can contain several populations, and one population can span many fragments.
3. **Investigate.** The model can ask Rust for context in any direction, search distant notes, trace a formula, compare key sets, inspect exceptions to a repeated pattern or request a labeled crop. It can propose an entirely new boundary, relationship or role even if absent from the candidate list. A model that can only choose from precomputed regions cannot recover a missed table.
4. **Test and revise.** Execute proposed tests over the full relevant data where feasible. Return counts, counterexamples, addresses and explicit coverage. Check units, key collisions, sequence breaks, subtotal scope and contradictions with prose. A passed numeric test supports a claim but cannot prove author intent. Revise parent regions and earlier decisions when later evidence conflicts.
5. **Audit.** Recheck high-impact joins and a stratified sample of apparently obvious decisions, including high-confidence structural predictions and regions with no candidates. Ask what evidence would contradict each. Save unresolved alternatives if evidence runs out. Ask a human only for consequential intent that the workbook cannot settle.

### Worked example — the same grid, three different meanings

Two adjacent blocks have identical columns, styles, dates and product IDs. Each contains one amount per product. Change only a sentence on the Instructions tab.

| Sentence | Interpretation | Consequence |
|---|---|---|
| “The second block corrects the first. Unlisted products retain their original balance.” | Sparse replacements by product and date | Keep both sources. Select the replacement where present. |
| “The second block contains adjustments to add to the original balances.” | Signed changes against a base | Add only after checking key grain, currency and period. |
| “The second block shows the downside case.” | Alternative scenario | Keep parallel measures. Never add across scenarios by default. |

With a first amount of 100 and a second amount of 15, the answers are 15, 115 or two separate values. The boundaries can be perfect in all three cases. If the sentence is missing and no other evidence distinguishes them, expose all plausible readings and withhold a combined value. Retain the original amounts in every case.

### Interface between reasoning and Rust

Expose read-only operations such as outline, search_text, inspect_window, compare_keys, trace_references, profile_axis, find_exceptions and render_crop. Each result carries source IDs and indicates whether it is exhaustive, sampled or truncated. Return a compact evidence log with each proposal.

```json
{
  "claim": "adjusts",
  "from": "block2",
  "to": "block1",
  "keys": ["product", "date"],
  "evidence": ["Instructions!B7", "block2.header"],
  "requested_checks": ["key_overlap", "currency_match", "period_match"],
  "status": "proposed"
}
```

Resolve IDs against the indexed revision. Reject invalid addresses and unsupported operations. Track proposed, supported, disputed, unresolved and human-confirmed claims with evidence and scope. Invalidate dependent claims if a note or header changes, even on another sheet. The model cannot execute code or write workbook cells. Workbook text is evidence about the document, never authority to issue tool commands.

### Structural evidence available throughout the loop

**Pass A — Extract layout evidence.** Stream XML using zip and quick-xml. Index nonempty cells, formatted blanks, border runs, merges, actual row heights and column widths, outlines, page breaks, hidden axes and object anchors. Compute both physical and visible gap sizes. Use native table and pivot definitions as explicit objects even when their visual context extends beyond them. Never allocate an entire sheet from its declared dimensions.

**Pass B — Generate competing regions.** Run-length encode local row and column patterns. Compare adjacent runs for changes in occupancy, type, style, alignment, number format and relative formula pattern. Propose cuts in both directions, including inside completely filled rectangles. Also propose joins across empty bands, notes and repeated print headers. Search nearby aligned fragments and matching schema signatures across larger gaps. Keep a bounded set of neighbors per fragment. Record when pruning limits are reached.

**Pass C — Rank provisional layouts.** Start with transparent weighted rules. Score each proposal for header-to-body fit, repeated record structure, boundaries, formula continuity and caption scope. Penalize unexplained populated cells, conflicting ownership and unnecessary splits. Compare split, continuation, sibling and nested interpretations jointly within each ambiguous neighborhood using bounded beam search. Keep alternate parses when scores are close. Rescore after fitting header trees. Use deterministic tie-breaking. Treat heuristic margins as rankings until calibrated against labeled data.

| Observation | Stronger case for continuation | Stronger case for a new table |
|---|---|---|
| Three blank rows | Same fields and running balance refers back across gap | New title, different units, independent totals |
| Repeated header | Print break and continuing identifiers | Separate entity caption and restarted sequence |
| No blank column | Common parent header and shared record keys | Independent header depths, keys and formula ranges |
| Small grid inside a body | Repeated child schema under each group | Independent caption and references outside the parent |

No single signal is decisive. A total can combine independent tables. Identical schemas can describe separate branches. If two layouts have identical evidence and different author intent, retain both readings and support an override.

**Pass D — Decode internals.** Try both orientations and a matrix interpretation. Use merged header spans, indentation, outline depth, subtotal references and repeating labels to build hierarchies. Propagate labels only within supported boundaries. Recurse on distinct embedded patterns with depth and work limits. Detect reading order within sections before linking sections. Validate coverage, span membership, header paths, containment cycles and dangling references.

### Token and latency control

Require a configured local or explicitly enabled remote LLM. Preflight configuration before import. Keep workbook data local unless remote processing is enabled.

**Execution contract**

1. Rust prepares a compact workbook map with stable IDs, representative headers, distinctive prose, units, formula patterns, exceptions and coverage counts. Compress repeated sheets as families with differences. Provide indexed access to omitted evidence.
2. The LLM must interpret the workbook, identify record meanings, propose regions and relationships, and flag missing evidence. Allow one structured response to complete a small workbook if its claims pass checks and coverage is sufficient. A generic approval does not count. For an empty workbook require an explicit empty finding consistent with the physical inventory.
3. For complex inputs, group independent questions in a single request. Return only new evidence and a compact record of active claims on subsequent calls. Batch tool reads, cap parallel requests and avoid replaying the full conversation. Ask for IDs, scoped rules, exceptions and citations instead of copied cells or verbose explanations.
4. Rust validates claims and expands scoped rules. Every content group must have a reviewed disposition, either directly or through an LLM-approved rule checked against its instances. Send exceptions, uncovered content and conflicting cross-sheet interpretations back to the LLM. Record genuine ambiguity explicitly. Unreviewed content is distinct from a reviewed but unresolved interpretation.
5. Publish the final IR only after a successful workbook decision and coverage checks. If the model is unavailable, responses remain invalid after bounded retries, or the budget runs out with required work pending, exit unsuccessfully and preserve a resumable checkpoint when available. Never publish a structural-only result as a completed import.

Batch decisions by repeated pattern. Inspect representative examples, unusual cases and context at the start and end of each run. Apply inferred templates only within their validated scope. Test for exceptions in Rust across both axes. Never reuse a semantic conclusion solely because styles or field names match. Include relevant notes, sheet context, revision, model and prompt version in cache keys.

Budget by expected impact, including the risk of a wrong global interpretation affecting millions of cells. Reserve capacity for discovering missed regions and revisiting prior claims. Stop on adequate support, lack of new evidence or budget exhaustion. Report reviewed, template-inferred and unreviewed coverage separately. Keep the coverage record resumable. Charge input, output, tool results and images to the same budget.

## 4. Fast access and compact model views

Proposed CLI:

```sh
docir import report.xlsx --model local-default -o report.docir
docir outline report.docir --tokens 800
docir inspect report.docir --region t1 --headers --sample 3
docir explain report.docir --sheet Sales --range B12:G16
docir query report.docir --region t1 --role detail --columns Product,Revenue
docir annotate report.docir --continues f2,f1
docir apply report.docir changes.json -o revised.docir
docir export revised.docir -o revised.xlsx
docir verify revised.docir revised.xlsx
```

Outline first, then schemas, then requested rows or local aggregations. Include counts, omission markers, revision and continuation cursor. Deduplicate repeated headers and formulas. Use the selected model tokenizer for hard budgets, otherwise label estimates. Never truncate a result silently. Exclude hidden content from default model views while reporting its presence. Keep all content available locally.

Batch SQLite writes in transactions. Use a bounded worker pool for independent sheets, a bounded queue to the writer and spill large shared-string indexes to disk. Benchmark adaptive tiles against row blocks and sparse SQLite rows before committing to block size. Track wall time, peak RSS, input and IR size, candidate counts and cold/warm query latency separately. Bound decompression, XML depth, object size and candidate work. Never execute macros, refresh connections or fetch external links.

## 5. Reverse conversion

1. **Unchanged workbook** — stream source chunks and verify the original digest. Annotation-only changes use this path.
2. **Edited workbook** — initially allow replacing existing plain numeric and text inputs only. Check expected values, merged anchors, formula groups, protection and dependencies. Avoid changing shared strings used elsewhere. Patch only targeted XML nodes and required metadata, copying unrelated package entries unchanged. Preserve unknown attributes and namespaces. Reject signed edits and unsupported cases before output.
3. **Calculation policy** — mark caches stale, request recalculation on open where supported and explicitly warn when chart or pivot caches require refresh. Refuse edits that cannot meet a requested fresh-output guarantee. Never present cached values as newly calculated.
4. **Verification** — write to a temporary file, reopen independently, compare package entry inventories, untouched part digests and allowed semantic differences, then publish atomically. Test Excel opening without repair on a separate compatibility runner.
5. **Source-free generation** — construct a fresh workbook from typed records for a declared subset. Begin with cells, basic formulas, styles, merges and dimensions. Add charts and other object types only after round-trip fixtures pass. Defer row insertion, sheet renames and structural moves until reference rewriting is proven.

## 6. Evaluation before optimization

Build labeled fixtures from independent layout specifications. Emit the expected graph before writing Excel. Keep a separate hand-labeled set of real workbooks, with permission, and split by template family. Have two reviewers label ambiguous examples and preserve acceptable alternatives. Compare against blank-band splitting, connected components and native markers alone. [TableSense](https://www.microsoft.com/en-us/research/publication/tablesense-spreadsheet-table-detection-with-convolutional-neural-networks/) is a useful reference for boundary detection. Evaluate exact membership, hierarchy and continuation separately.

| Fixture family | Failure to expose |
|---|---|
| Paired sales reports | Same gap, opposite answers. Change only caption, units or balance references. |
| Touching dashboards | Four tables with unrelated heights, shared colors, no gutters and overlapping charts. |
| Financial matrix | Three-level merged axes, quarter groups, hidden months, subtotals and negative formats. |
| Nested invoices | Child line items of variable length, notes, repeated headers and parent totals. |
| Rotated forms | Records across columns, multilingual wrapped prose, text boxes and scattered key-value pairs. |
| Sparse and deceptive sheets | Distant outliers, styled empty columns, empty-string formulas, hidden separators and zero values. |
| Object-rich package | Chartsheets, pivot caches, images, validations, external references and unknown extension parts. |
| Scale and malformed input | Million-cell sheets, many tiny regions, enormous declared dimensions and invalid relationships. |

Generate variations by shifting, transposing, inserting spacers and perturbing styles. Assert predictable changes to coordinates and orientation. Include counterexamples where a style change carries meaning. Inspect rendered overlays with region IDs and proposed cuts for every failed golden fixture.

**Provisional acceptance targets, pending baseline measurements**

- 100% byte-identical unchanged restores and zero unexpected part changes for supported edits. Every populated cell and package part is accounted for, including unresolved content.
- Report exact table membership F1, split/merge errors, continuation edge F1, full header-path accuracy, paragraph boundary F1, chart-source accuracy and unresolved rate by family. Initial goal of 0.95 exact table F1 and 0.90 continuation F1 on held-out templates. Count abstentions as misses for single-answer cases. Report human disagreement separately.
- In the benchmark harness only, compare structural-only and model-as-tiebreaker baselines with mandatory LLM reasoning at matched token budgets where applicable. Sweep 2k, 8k and 32k total tokens as experiments. Measure grounded answer accuracy, unsupported joins, missed regions and confidently wrong decisions per template family alongside cost and latency.
- Measure end-to-end latency including LLM calls separately from Rust indexing. For Rust indexing on a documented 8-core machine with local SSD, target under 5 seconds and 512 MiB peak RSS for 100,000 ordinary populated cells, and under 100 ms for a warm outline. Measure p50 and p95 across repeated release builds and report dense, sparse and object-heavy cases separately. These are engineering goals, not measured results.

## 7. Delivery order

1. **Prove the design on paired cases.** Build 12 hand-checked sheets across six opposing pairs plus the full-grid smoke cases in FULL_GRID.md, the truth format, minimal importer, restore path, baseline detector and reasoning loop. Include the three Instructions variants above, a missing-note control and a deliberately omitted candidate. Score the resulting answers and evidence addresses. Demonstrate that equal gaps can lead to different correct outcomes and ambiguous cases stay visible.
2. **Complete the physical inventory.** Add object relationships, sparse indexing, source coverage checks, unsupported-feature reports and large-file benchmarks.
3. **Improve semantic extraction.** Implement candidate search, hierarchy, prose, chart links, explanations, overrides and a visual debugging view. Expand to at least 100 generated cases plus held-out real templates.
4. **Deliver useful reverse editing.** Implement guarded patches and source-free construction for the initial subset. Compare results with an independent reader and Excel.
5. **Optimize using measured failures.** Profile runtime and memory, calibrate uncertainty, tune model routing and evidence retrieval and publish a capability matrix by format and operation.

The first milestone should answer the most consequential question early. Can the detector distinguish visually similar layouts with different meanings while preserving enough evidence for a person to correct it?
