# docIR JSON 1.0

Send one UTF-8 file named `report.ir.json`. The recipient can read it with a normal JSON parser. The file includes the original workbook, including hidden sheets and embedded assets. For an LLM, extract only relevant elements and cells and omit the archive.

| Key | Meaning |
|---|---|
| version | String `1.0` |
| document | Format, package part count, detected object metadata and review information including model, summary and usage. Object metadata is partial. |
| sheets | Workbook order. Each sheet has an ID such as S1, name, visibility state, XML path, populated row and column extents, cell count and merged ranges. |
| elements | Each entry has an ID such as E1, sheet ID, kind, title, meaning, ranges, headers and evidence address. A table may span several disconnected ranges. |
| relationships | Directed edges with from and to element IDs and a relation such as explains, child_of or adjusts. IDs are local to this export. |
| cellFields | Ordered names for the six fields in each cell. |
| cells | Object keyed by sheet ID. Each array contains populated cells in row then column order. |
| originalXlsxBase64 | Standard Base64 encoding of the complete original XLSX bytes. Required for lossless restoration. |

Coordinates start at 1. A1 ranges are inclusive. A single address denotes one cell. A range may include blanks. Read `ranges` to find actual membership and `headers` for the header subset. The elements represent model interpretations.

A cell such as `[4,4,"30","n","C4-B4",2]` has row 4, column 4, stored value 30, numeric type, a formula and style index 2. Stored values are strings. The type is the Excel XML type code, with an empty code for the default. Shared strings are resolved to text. A formula excludes its initial equals sign. A formula value may be missing or stale. Style indices refer to the embedded workbook. Blank formatting, unsupported objects and other unindexed features remain in the original archive.

## Read with Python

```python
import json

with open("report.ir.json", encoding="utf-8") as source:
    ir = json.load(source)
for item in ir["elements"]:
    if item["kind"] == "table":
        print(item["sheet"], item["title"], item["ranges"])
first = ir["sheets"][0]["id"]
for cell in ir["cells"][first][:5]:
    print(dict(zip(ir["cellFields"], cell)))
```

Opening a JSON file in docIR rebuilds the physical index locally and checks sheets and cells against the embedded workbook. Invalid references or overlapping assignments on populated cells fail validation. Restore Excel returns the original archive. Editing JSON cell values cannot change the restored Excel file. For very large files use a streaming JSON reader in downstream applications. The current docIR importer holds the JSON in memory.

## Browser decoder

Open Decoder to preview the JSON locally. The browser reads the cell arrays directly and accepts a missing originalXlsxBase64 field in this mode. Keep elements and ranges consistent when editing the JSON. Preview uses those annotations as supplied.

Download original Excel extracts the embedded archive, when present. Build Excel from JSON generates a fresh workbook from sheet names, visibility, cells, formula expressions and merged ranges. For formula cells, the formula takes precedence over the cached value. Excel recalculates on opening. The rebuilt file omits styles, date formats, drawings, charts, defined names, native tables and other package features. Date serials may appear as numbers. Formulas that require omitted features may need adjustment.
