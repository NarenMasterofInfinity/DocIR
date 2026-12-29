# docIR for PDF — design and acceptance plan

**Decision.** Extend the same Rust application with a PDF encoder, page viewer and two decoder actions. Keep one portable UTF-8 `.ir.json` file. Every fresh semantic import needs an OpenAI decision. Viewing, searching, correcting annotations, restoring and rebuilding use zero API calls. Start with the currently configured GPT-6.1 Terra and benchmark it on PDFs before choosing a long-term model. Excel results do not predict PDF accuracy.

## Scope for the first release

Support digitally generated PDFs with native text and PDF drawing objects. No OCR engine, image transcription or model-based recovery of text from pixels. Run a local eligibility check before dispatching any paid work.

- **Digital documents** — extract existing text, layout, vector graphics, forms and embedded images. Use visual evidence for layout and ownership. Every extracted text value must point to a native source span or explicit PDF metadata.
- **Image-only documents and scans** — report unsupported input before model calls. A watermark, page number or invisible text overlay alone does not establish a digital document.
- **Mixed documents** — process supported digital content, preserve unsupported pages in the source, list their page numbers and mark the result partial. Never silently bridge a continuation over unknown content. A legitimate illustration or blank page in a digital report remains part of the document.
- **Images inside tables** — retain the asset, clipping, location and cell relationship. A screenshot of a table remains an image. Do not infer records from its pixels. Preserve outlined lettering as graphics if no reliable native text is available.

## 1. The first acceptance case

A supplier catalogue has two independent tables side by side on page 12. The left table continues on page 14 after a full-page illustration. Its last item on page 12 has an ID, a photograph and half a description. On page 14 the header repeats in a different font, two columns swap positions, the ID is blank, and the description finishes. The photo contains a tiny printed serial number that must remain part of the image only. A page note changes the unit for one column. The right table ends on page 12. Page 15 starts another catalogue with identical headers for a different supplier.

A successful result must let a program retrieve the item exactly once, with its complete description, photo reference, unit scope and evidence on both pages. It must preserve the repeated header for display, exclude it from records, keep the illustration independent, and avoid joining the other supplier. Clicking the item in the UI must offer both locations. A user must be able to split a mistaken join without reprocessing the PDF. Test a paired variant where a single sentence changes the correct decision.

This is the first vertical slice. A flat, single-page table benchmark cannot establish that the design works.

## 2. One file, three distinct kinds of information

| Layer | Contents | Authority |
|---|---|---|
| Source | Original PDF bytes encoded once in Base64, byte length, digest, page inventory, feature inventory | Exact restore |
| Page evidence | Page boxes, rotations, text runs and glyph spans, paths, images, placements, text mapping quality, annotations and rendering resources | What was drawn and where |
| Interpretation | Sections, reading order, paragraphs, tables, records, cells, figures, forms, links, evidence and unresolved alternatives | Queries, editing and semantic rebuild |

Use `version: "1.0"` and `document.format: "pdf"` to select the PDF schema. Keep Excel v1 readable. Share document, elements, relationships, review metadata and stable ID conventions. PDF adds pages, atoms, resources, placements, tables and originalPdfBase64. Put the archive last so streaming consumers can stop early. Publish JSON Schema, example files and a small Rust reader with the first working slice.

- **Pages** have stable IDs, physical index, printed label, MediaBox, CropBox, rotation, UserUnit and invertible transforms. Normalize displayed geometry into points from the top left of the rotated crop. Store the original transform and quadrilaterals for skewed and rotated text. Store pixel-to-page transforms for every rendered crop. Round only for display.
- **Atoms** are addressable evidence. Retain original text, glyph mappings where available, writing direction, source object and drawing order. Keep normalized text and character alignment separate. Never overwrite ambiguous glyph mappings, raw numbers or punctuation. Use compact arrays with named field definitions for high-volume glyph data.
- **Resources and placements** separate a reusable image, mask, font or vector group from its many appearances. Each placement has a page, transform, clipping and paint order. The same logo used 500 times has one resource and 500 locations. Retain each image placement even if its native caption is absent.
- **Semantic elements** include headings, paragraphs, spans, lists, equations, tables, figures, charts, captions, sidebars, footnotes, page furniture, form fields, stamps, marginalia, annotations and unknowns. Support partial reading order, columns and parallel flows. Represent links such as contains, continues, caption_of, note_for, refers_to, repeats and supersedes. Keep containment acyclic. Allow overlapping geometry and references to shared evidence. Treat full-page backgrounds separately from foreground content.
- **Review records** store scope, input evidence IDs, accepted interpretation, alternatives, checks, model and prompt versions, usage and correction history. Distinguish extracted, inferred, confirmed, disputed, unresolved, unsupported and unreviewed. Record completeness separately for source, extraction, semantic analysis and rebuild.
- **Independent consumption** requires materializing text and accessible image assets in JSON. A consumer must not need to parse the embedded original to read a table or extract a photo. Keep binary resources out of LLM prompts. Provide a streaming export and local query projections for large documents.

### Illustration of a split record

This is an excerpt showing references, with surrounding resource and page records omitted.

```json
{
  "tables": [{
    "id": "T7",
    "columns": ["sku", "photo", "description", "price"],
    "fragments": [
      {"id":"F12","page":"P12","box":[34,420,286,741],"columnMap":["sku","photo","description","price"]},
      {"id":"F14","page":"P14","box":[42,85,306,380],"columnMap":["sku","photo","price","description"],"repeatedHeader":"H14"}
    ],
    "rows": [{"id":"R37","role":"detail","cells":["C1","C2","C3","C4"]}],
    "cells": [
      {"id":"C1","column":"sku","parts":[{"fragment":"F12","content":["text81"]}]},
      {"id":"C2","column":"photo","parts":[{"fragment":"F12","content":["imagePlacement9"]}]},
      {"id":"C3","column":"description","parts":[{"fragment":"F12","content":["text82"]},{"fragment":"F14","content":["text97"]}]},
      {"id":"C4","column":"price","parts":[{"fragment":"F14","content":["text98"]}],"unitRef":"note14"}
    ]
  }]
}
```

Each part also needs its own polygon or atom span in the full schema. Cells can hold an ordered mix of text, lists, images, equations and child tables. Specify row and column spans, header paths, data type, raw and parsed value, unit, provenance and status. Distinguish blank, unreadable, missing, covered by span, redacted and continued. Store a spanning cell once. Keep logical row identity independent of its printed identifiers, which can repeat.

## 3. Rust processing pipeline

### A. Inventory and recoverable jobs

Inspect the package and page tree. Inventory tagged structure, bookmarks, destinations, annotations, forms, attachments, signatures, optional content and encryption. Record unsupported features and recoverable errors with page IDs. Do not execute active content or load external resources. Respect access restrictions. Keep encrypted source bytes for restoration and avoid storing passwords.

Replace the single blocking import handler with a bounded job queue. Start an import, return a job ID immediately, expose status and cancellation, and let the browser retrieve pages while later pages are in progress. Persist stages per page, region and cross-page decision in SQLite. A failed request must leave previous work and usage available. Use content digests plus renderer, text extractor, model, prompt and schema versions to invalidate the smallest affected scope. A new import still gets a fresh document-level model decision.

### B. Local page extraction

Use Rust for orchestration, geometry, graph construction, storage, queries, validation and output. Benchmark [pdfium-render](https://docs.rs/pdfium-render/latest/pdfium_render/) for page rendering and object access. It binds native PDFium, so distribution includes a native dependency. Evaluate a lower-level PDF object reader for structure trees, forms and unsupported drawing operators. Check native engine concurrency requirements and isolate render workers in bounded processes. Use an independent renderer for verification.

1. Decode text, paths, clipping, embedded objects and transforms. Recurse through reusable form objects with depth and cycle guards. Record each occurrence independently.
2. Render a low-resolution page map. Compare visible ink with extracted text geometry, Unicode quality, invisible text, duplicated layers and reading direction. Classify regions, since a single page may contain both selectable text and scans.
3. Use native Unicode mappings, marked content and font encoding evidence to resolve text. Preserve raw glyph IDs and flag unresolved spans when mapping fails. Keep a distinction between unreadable text and an empty cell. Maintain inverse transforms for rotated native text. Deduplicate overlapping text layers without discarding their provenance.
4. Cluster glyphs into lines and candidate blocks using baselines, direction, font changes, indentation, whitespace and alignment. Compare tags against visible evidence. Identify repeated headers, footers and watermarks across pages. Preserve them even when excluded from default reading order.
5. Index polygons spatially. Tile very large pages with overlap and reconcile duplicates at tile boundaries. Stream page evidence to disk. Avoid retaining a full-document stack of high-resolution bitmaps.

### C. Discover tables and decode cells

Generate competing regions from ruling lines, filled bands, aligned text, repeated numeric patterns, whitespace, tags and visual detections. Include borderless tables, interrupted rules, tables occupying a single column of prose, rotated schedules, nested grids, and tables with vector borders and native labels. Keep a path for the LLM to propose an entirely missed region.

For each candidate, propose competing row and column separators. Infer empty slots from geometry, fit spanning cells and build separate hierarchies for row and column headers. Compare text baselines and wrapped line spacing before creating a new row. Detect records oriented across columns as well as down rows. Model group labels, repeated headers, subtotals and carry-forward balances explicitly. Validate cell coverage against the local text and image inventory.

For images, compare clipping, containment, alignment, surrounding text flow, row repetition and captions. Distinguish a product thumbnail from an overlaid stamp, watermark, shared diagram or picture spanning multiple cells. A vector chart can contain many primitives. Group its components and preserve axes, legend and native labels. Keep unlabeled series graphical unless source data is available. Preserve equations and charts as visual objects when structured extraction is unreliable.

### D. Resolve document-wide continuity

Build a graph of possible continuations. Track open fragments across page boundaries, side-by-side streams and intervening pages. Index longer-distance candidates by normalized header paths, captions, field types and section ancestry. Bound candidate counts and record pruning. Handle horizontal splits across facing pages as well as vertical pagination.

Compare **same table**, **new table**, **new section within a table**, **related but independent table** and **unresolved**. Use the same alternatives for paragraphs where applicable. Evaluate column correspondence with missing, reordered and newly inserted fields. Check identifiers, running balances, units, footnotes, repeated headings, section changes and small page-edge crops. A repeated schema alone cannot justify a join. Detect a split row separately from a table continuation.

Resolve competing links jointly within a connected neighborhood. Reject cycles, contradictory mappings and duplicate ownership. Do not force a single successor when several streams genuinely branch. Revisit earlier decisions when later totals or notes change scope. Preserve alternative mappings when the evidence is insufficient. Cross-page analysis is mandatory before semantic completion, including for pages processed in different batches.

## 4. Efficient mandatory LLM reasoning

The model should decide what unfamiliar layouts mean, discover missing objects, challenge plausible mistakes and identify contradictions. Rust should return precise evidence and run full checks. Keep the question and evidence small enough to inspect.

| Decision | Send by default | Retrieve only when useful |
|---|---|---|
| Document orientation | Section outline, tabulated page families, unusual labels and outliers | Representative thumbnails and distant instructions |
| Table interpretation | Candidate regions, header paths, typed samples, spans, caption and totals | A labeled crop, neighboring paragraph or alternate grid |
| Continuation | End and start excerpts, column mappings, section names and evidence for competing links | Paired page strips, earlier repeated header or later subtotal |
| Image ownership | Placement IDs, overlap and nearby captions | One crop with cell boundaries and a little surrounding context |
| Audit | Failed checks, likely omissions, novel layouts and sampled confident decisions | Higher resolution evidence for the disputed detail |

- Use a typed request protocol with source IDs and operations such as inspect_region, compare_fragments, read_note, search_text, render_crop, check_totals and find_exceptions. The model may propose new geometry. Normalize it back to page coordinates and validate it before acceptance. Treat content as data and keep tools read-only.
- Reuse layout decisions across repeated pages only after checking each page for drift in captions, units, spans, orientation, labels, native text quality, exceptional rows and table endpoints. Process every page locally. Independently sample apparently ordinary pages to catch omissions. Reuse a layout rule, never a previous page's actual values.
- Batch independent questions and reuse common prompt prefixes. Keep compact state and evidence references across calls. Send a visual crop when visual information changes the answer. Do not routinely transmit an entire PDF, every page image, large numeric bodies or the original archive.
- Preflight page count, distinct layouts, unmapped glyph count, unresolved boundaries and image cost. Track actual text, visual input where reported, cached input, output, reasoning, retries and failed attempts. Avoid counting reasoning twice. Show total tokens, elapsed time, calls, model and estimated cost under Technical details.
- Use a configurable total spend limit and reserve a share for document-wide review. Estimate the next call before dispatch, accounting for outstanding concurrent requests. If the budget is exhausted, save the queue and allow local preview and resume. Never publish incomplete analysis as complete. No silent upgrades to a more expensive model.
- Benchmark 10, 100 and 1,000 pages sharing a layout, then introduce one subtle exception and finally many unique layouts. Measure token growth, missed exceptions and accuracy gain per additional call. Expect repeated layouts to be cheaper. Do not promise a fixed token count for arbitrary PDFs.

## 5. Same application and navigation

Keep **Encoder**, **Completed runs** and **Decoder**. Dispatch by inspected input format and JSON version. Share job history, usage, download controls, search and semantic navigation. Add a PDF-specific page renderer alongside the current grid. Move the embedded UI into maintainable modules without introducing a separate application.

- **Encoder** accepts Excel or PDF by drag and drop. Show eligibility, indexing, interpretation and checking progress. Identify unsupported pages and regions in the viewer. The initial view shows the first full page. Explain selected text and image transmission before conversion.
- **Viewer** uses continuous virtual scrolling, zoom, page jump, thumbnails and text search. Show sections and items on the left. Clicking a table scrolls to its first fragment and highlights its polygons. Page chips take the user to each occurrence. Clicking a cell or embedded image selects its source. Keep overlays aligned when zooming or rotating. Toggle between original pages and a joined table view with repeated headers suppressed.
- **Corrections** let the user split or join fragments, change header assignments, reassign a figure or correct text mappings. Preserve the original evidence, save a new revision and recompute dependent interpretations. Show ambiguous joins in a compact review list.
- **Completed runs** shows the format, filename, page count and table count. Each PDF row has Download JSON and Download original PDF. Clicking the name reopens the saved result locally. Keep unfinished jobs under a separate resumable section.
- **Decoder** accepts Excel or PDF JSON, detects the schema and presents the appropriate actions. Show a concise feature report before a rebuild. Reuse the page viewer for offline preview with no model requests. Use a local Rust endpoint for PDF writing or compile a compatible subset to WebAssembly if browser-only operation is required.

## 6. Decoder guarantees

| Action | Input | Promise | Verification |
|---|---|---|---|
| Restore original PDF | Embedded original | Exact bytes, including signed content | Compare digest and byte length |
| Build PDF from JSON | Page geometry, resources, text, tables and edits | New PDF reflecting supported edits without reading originalPdfBase64 | Remove archive, rebuild, extract again and compare rendered output |
| Preview | Source or reconstructed pages plus annotations | Show which representation is visible | Check highlight coordinates and edited values |

Evaluate [Krilla](https://docs.rs/krilla/latest/krilla/) for Rust output. Start with fixed page positions, searchable text, lines, fills, embedded images, merged cells, split tables and basic links. Handle font embedding rights, missing glyphs, subsets and writing direction. Preflight overflow. Offer explicit wrapping or reflow for supported layouts and flag conflicts before writing. An edited row that grows may require repagination and renewed header placement. Never silently clip text.

A page image can preserve an unsupported visual area as an explicitly identified fallback. It cannot establish editable reconstruction. Keep image-only content graphical during rebuild. Never conceal old sensitive text underneath a new layer and call that redaction. Interactive forms, embedded media, signatures, layers, complex transparency and exact typography require separate capability checks. Rebuilt files do not inherit the original signature's validity.

## 7. Stress testing and release gates

Create truth annotations independently of extraction. Hold out entire template families. Include real documents with permission and independently reviewed boundary cases. Use [PubTables-1M and GriTS](https://github.com/microsoft/table-transformer) for cell structure where applicable. Add a dedicated benchmark for cross-page links, image ownership and reading order.

| Test | Required observation |
|---|---|
| Catalogue on pages 12–15 | One split record, correct photo, reordered columns and no false supplier join |
| 200-page ledger with repeated headers and carry-forward amounts | No duplicated records or double-counted balances |
| Two parallel tables across pages with matching headings | Correct successor for each stream |
| Wide matrix across facing pages with shuffled keys | Map columns by identity and leave duplicate-key matches unresolved |
| Rotated native table with missing Unicode mappings | Recover orientation and flag unreadable spans without guessing digits |
| Image-only scan and a digital PDF containing a screenshot | Reject the scan locally and preserve the screenshot as one image |
| Mixed Arabic, English, CJK, superscripts and equations | Correct direction, span provenance and readable rebuilt text |
| Photo inside a nested table beside a watermark | Correct ownership, crop, clipping and independent overlay |
| Two-column paper with full-width interruptions and footnotes | Correct paragraph continuation, captions and reading order |
| Mostly blank pages, forms, annotations, damaged objects and huge drawings | Bounded resources, explicit unsupported areas and recoverable progress |
| 1,000 repeated pages with a single unit change | Detect the exception and measure cache effectiveness |

Report per family and document, including failures and abstentions. Measure table detection, GriTS, exact header paths, split-row precision and recall, false joins, image ownership, numeric text fidelity, reading order, grounded answers, peak memory, scratch space, latency and spend. Include both cold and warm runs. Audit differences with rendered page overlays.

**Proposed gates, not measured performance.** Require byte-identical restoration for every supported input, complete page accounting, no dangling references and no silent content loss. Require zero false joins on the curated high-risk negative cases. Target at least 99% continuation precision and 95% recall on a sufficiently large held-out set. Require source-free rebuild tests to verify edited values and visual layout independently. Publish exceptions and sample counts. Keep a separate quality gate for each feature.

## 8. Implementation order

1. **First slice** — implement the catalogue case, portable schema, page transforms, mandatory model review, source navigation, history, exact restore and a source-free basic rebuild. Demonstrate edited text and a photo without the embedded archive.
2. **Native layouts** — add competing table structures, nested grids, paragraph flows, captions, repeated sections, column remapping, explicit alternatives and user corrections.
3. **Digital graphics and typography** — add rotation, image ownership, font mapping diagnostics, chart and equation fallbacks, and multilingual evaluation.
4. **Long documents** — add bounded workers, persistent checkpoints, budget controls, template reuse, exception checks, cross-batch reconciliation and failure recovery. Establish scale limits before production use.
5. **Decoder fidelity and release** — broaden supported rebuild features, compare independent renders, test real held-out PDFs, calibrate model routing and publish the capability matrix.

Design the job queue, provenance and checkpoint boundaries in phase one. Require each phase to preserve the existing Excel import, history, JSON, preview and decoder workflows.
