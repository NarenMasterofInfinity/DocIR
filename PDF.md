# Digital PDFs in docIR

Use the Encoder to import a digital PDF (up to 64 MiB). On Linux, install Poppler utilities, MuPDF tools, GNU coreutils and util-linux. The Rust server calls pdftohtml, pdftoppm and mutool under timeout and prlimit. Use trusted files. No OCR runs. Image-only input is rejected before review. A page with a dominant raster and fewer than 80 native characters is marked unsupported. This is a heuristic. Existing OCR text layers, unusual encodings, watermarks and illustrated pages can fool it.

Fresh imports send selected native text, positions and image placeholders to the configured OpenAI model. The application samples the first and last two lines of runs with repeated horizontal layout. It keeps all the original text locally. Each request covers up to 16 pages, fewer if the evidence approaches 90 KB. Recent titles, columns and preceding lines provide context between batches. Limits include 500 pages, 75 KB of evidence per page, 6,000 output tokens per request and 135 MB of encoded visual resources. A failed review can still incur charges. No automatic retries or resumable PDF checkpoints.

## Inspect a result

Open Completed runs and choose Suppliers.pdf. Select Atlas / stock, choose record 14 and switch between pages 1 and 3. The yellow overlay marks the relevant parts of the printed record. The photo is recorded as an image reference. The page 3 price and description appear in the opposite order. Technical details shows the table records, source positions and usage. The full JSON additionally contains image bytes and the original PDF. Treat it as sensitive. The decoder previews saved page images, restores the original exactly, or builds a separate PDF locally. Only the rebuild sends layout data back to the local Rust server. None of these actions calls OpenAI.

## JSON contract

- PDF IR uses numeric version 1 and document.format equal to pdf. Excel has a separate schema.
- pages contains native atoms, straight line segments and JPEG previews. Atom positions and fragment boxes use points measured from the top left. A box is [x,y,width,height]. Page numbers and layout lines start at one. Atom and asset indexes start at zero.
- assets contains deduplicated base64 image bytes. An atom's asset field identifies the image placement.
- review.regions contains tables, headings, paragraphs, footers and standalone images. Each table's fragments retain the original column order, header count, source atom indexes, page notes and bounds. Its records contain locations and cells keyed by the canonical column name. Each cell has text, images and sources expressed as [page,atom]. Missing cells are omitted. Use these records for downstream processing. Omit previews, originalPdfBase64 and unused assets from model inputs.
- review.usage has one entry per model request. originalPdfBase64 holds the exact source bytes.

## Local commands

```sh
cargo run --release -- import input.pdf output.ir.json
cargo run --release -- restore output.ir.json exact.pdf
cargo run --release -- rebuild output.ir.json rebuilt.pdf
cargo test --offline pdf::
```

Only import uses the API. Rebuild reads pages and assets, independent of originalPdfBase64. Edit page atoms for layout changes. Editing derived records alone does not change rebuilt pages. Rebuild approximates text with Helvetica, substitutes a question mark for non-ASCII characters and draws extracted images and straight rules. For original typography, complex vector artwork, links, interactive forms, signatures or annotations, use the original download. No general nested table, arbitrary rotation, merged cell or figure interpretation guarantee. Paragraph grouping and column assignment use spatial heuristics. Sampling can miss semantic changes in repetitive layouts.

## Regression cases

The checked-in PDFs under tests/pdf are synthetic. Regenerate equivalents with scripts/pdf_fixtures.py using Pillow and ReportLab. The offline test replays captured Terra decisions and checks extraction, source restoration, reopening, rebuilt text and image counts. New model decisions can vary.

| Fixture | Expected result | Observed Terra tokens |
|---|---|---:|
| Suppliers | 4 pages, 3 tables, 50 records, 41 photos in cells, split description over an intervening illustration | 2,346 |
| Ledger | 12 pages, 4 independent registers, 516 records, 4,128 values | 4,203 |
| Schedule | 18 pages, one register spanning two calls, 576 records, 3,456 values | 6,884 |
| ImageOnly | Rejected locally | 0 |

## Figures and images

In the PDF viewer choose **Figures** for detected plots and diagrams or **Images** for standalone embedded images. Select a result to highlight it and use **Download image** for the individual asset. No extra API call is needed for figure detection.

In review.regions, entries with kind equal to figure have a title, figureType, source, zero-based asset index and fragments. Decode assets[asset] as base64 PNG. The fragment box covers the visual panel. Its atom indexes reference native page labels and the nearby caption where available. pages[].figures stores the crops' placement and references for rebuilding. Vector chart crops render at 144 dpi and are placed back as PNGs. They are not editable chart series.

Detection uses framed vector shapes and captions. On image-dominated pages embedded in a digital document, geometry alone can also identify likely plot frames. These are labeled Possible chart. Page rotation is retained. Image-only pages remain unsupported for text and table extraction, with no OCR. Unframed, low-contrast or unusually drawn charts may be missed, and types are estimates.

### Caption-independent detection and overlapping content

The detector classifies vector geometry before attaching captions. A workflow can be unframed when straight connectors link at least three boxes. Repeated parallel lines between the same boxes suggest a ruled table. For figures, caption contains the native caption or null. The display title falls back to the figure type. Model-generated table titles are logical names and may be inferred.

When a proposed table uses only a vector figure's source atoms and covers at least half its non-caption atoms, the figure owns that content. An independent table with additional source atoms remains separate. Heatmaps expose dataRows with native values and page-local atom references in printed order, including axis labels. These rows do not count as table records.

Replaying the original model decisions for the two 74-page benchmarks produced matching positions for all 137 table fragments and all 64 figures in each file. Both had 128 logical tables and 1,139 records. This comparison tests the local extraction and grouping changes. A new OpenAI review can differ.
