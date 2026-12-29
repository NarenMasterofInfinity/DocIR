# docIR

A local Rust application for exploring Excel workbooks and digitally generated PDFs. It builds a portable JSON intermediate representation (IR), keeps source evidence and offers a browser viewer and decoder. OpenAI review is used for structural decisions. No OCR is performed.

## Quick start

Requirements are stable Rust/Cargo, a C toolchain, CMake, Poppler (`pdftohtml`, `pdftoppm`), MuPDF (`mutool`), GNU coreutils and util-linux (`timeout`, `prlimit`). On Debian or Ubuntu, install `build-essential cmake poppler-utils mupdf-tools coreutils util-linux`.

```sh
cp .env.example .env
# Set OPENAI_KEY in .env
cargo run --release
```

Open <http://127.0.0.1:4317>. Choose an `.xlsx` or digital `.pdf`. Set `OPENAI_MODEL` in `.env` to select a model. The default is `gpt-6.1-terra`.

The app has three tabs. Encoder imports and reviews documents. Completed runs reopen saved results without an API request. Decoder accepts a JSON IR, previews it, downloads the exact embedded source, or independently rebuilds an approximation from the JSON.

## Architecture

```mermaid
flowchart TD
  U[Browser UI] -->|localhost upload, open, runs| S[Rust tiny_http server]
  S --> X[Excel parser]
  S --> P[PDF native-layout extractor]
  X --> DB[(SQLite run store)]
  P --> DB
  X --> L[OpenAI Responses API]
  P --> L
  L --> X
  L --> P
  DB --> J[Portable JSON IR]
  J --> V[Browser viewer and decoder]
  J --> R[Source restore or independent rebuild]
```

The server binds to `127.0.0.1:4317` and serves the embedded single-page UI. It owns the API key and serializes requests. Completed runs use private SQLite files beneath `.docir-runs/`. Temporary upload and extraction data is created in per-process private temporary directories. The original source bytes are retained for exact download and restoration.

### Excel path

`src/excel.rs` reads XLSX ZIP/XML parts and indexes sparse worksheet cells into SQLite. `src/review.rs` samples row and column structure, makes bounded Structured Output requests to the OpenAI Responses API and validates the returned regions and links. Large workbooks can be reviewed in smaller sheet groups. `src/portable.rs` streams a portable JSON package with the manifest, regions, relationships, cell evidence and original XLSX bytes. Excel restore extracts the embedded original. The browser decoder can also rebuild a basic workbook from JSON values and formulas.

### PDF path

`src/pdf.rs` runs Poppler and MuPDF tools under time, memory and file-size limits. Poppler extracts native positioned text and embedded images. MuPDF trace output contributes vector paths and rules. Native text and compact coordinates are sent in bounded page batches to the configured model for table boundaries, columns, continuation and wrapped-row decisions. Local code maps decisions back to source atoms, retains images and page previews, groups paragraphs and links page fragments.

`src/pdf/figures.rs` independently detects vector charts and connector-linked diagrams without requiring captions. It renders figure crops as PNG assets. Image-dominated pages are checked for likely framed plot panels using geometry only. This does not read image text or recover table data. Heatmap values remain native text in `dataRows`; source atom references keep figure and table ownership from double-counting the same content.

PDF restore returns the exact embedded source. Rebuild constructs a new PDF from the JSON page atoms, image assets, straight lines and detected vector-figure crops. Rebuild is a layout approximation, not an exact regeneration of original PDF features.

### IR and evidence

JSON is the interchange format described in [FORMAT.md](FORMAT.md) for Excel and [PDF.md](PDF.md) for PDFs. It stores document structure, page or cell coordinates, source references, assets, model name, token usage and the original document. The original source is authoritative for exact restoration. Derived elements retain source locations so downstream deterministic code or another model can inspect and challenge the interpretation.

PDF positions use points from the page's top-left. Image and figure assets are base64 strings in the JSON package. PDF table records contain canonical columns, cell text, image references, atom evidence and locations across pages. Figure entries have a classification, optional source caption, inferred display title, crop box and asset reference. No caption is required for classification.

## Commands

Use new output paths because CLI output creation fails if a file already exists.

```sh
cargo run --release -- import workbook.xlsx workbook.ir.json
cargo run --release -- import report.pdf report.ir.json
cargo run --release -- export saved.docir saved.ir.json
cargo run --release -- restore workbook.ir.json restored.xlsx
cargo run --release -- restore report.ir.json exact.pdf
cargo run --release -- rebuild report.ir.json rebuilt.pdf
cargo test --offline
cargo clippy --offline -- -D warnings
```

Only import makes model requests. JSON open, export, source restoration and PDF rebuild are local. Some stress fixture regression tests replay checked-in model decisions and need their fixture PDFs. The ignored live integration tests make paid API requests.

## Security and limits

Keep `.env` private. The browser never receives the OpenAI key. Inputs may send native text, labels, formulas, selected hidden workbook data, page positions and sampled structural context to the configured OpenAI model. Requests set storage disabled. Saved JSON contains the original document and should be treated as sensitive. Only open trusted files.

PDF input is limited to 64 MiB in the browser. JSON upload is limited to 256 MiB. The PDF pipeline caps pages, resources and per-request evidence. Scanned or image-only PDF text is not OCR'd. Unsupported pages remain visible in page previews and exact source restoration. Embedded figures may be detected geometrically, but unframed or unusual graphs can be missed. Classification is an estimate. Table layouts and continuation decisions can still be wrong, so inspect important results against the source.

The viewer highlights tables and figures and shows token usage. PDF figure crops can be downloaded separately. The rebuilt PDF has limited typography and appearance compared with the original. For exact appearance, download the original PDF. Excel's browser rebuild likewise omits many advanced features, so use exact source restoration when fidelity matters.

## Test workbooks

`tests/pdf/` contains synthetic PDFs and regression decisions for side-by-side tables, split rows, images in cells, repeated register pages, wide layouts and a no-caption workflow. `complex-items/` contains two 74-page stress PDFs, including the no-caption variant. Generated `.ir.json` outputs are ignored by Git because they include full source documents and large page previews. See [PDF.md](PDF.md), [PDF_PLAN.md](PDF_PLAN.md), [PLAN.md](PLAN.md) and [FORMAT.md](FORMAT.md) for the PDF plan, Excel design and JSON details.
