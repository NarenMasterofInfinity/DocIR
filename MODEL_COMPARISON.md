# Model comparison for docIR

One run per model per synthetic workbook with low reasoning effort. The three models ran concurrently, each processing seven cases sequentially. Latency includes parsing, inference, any additional passes and validation. Treat these as exploratory measurements.

| Model | Structural checks | Requests | Total tokens | Median time | Estimated cost for seven imports |
|---|---:|---:|---:|---:|---:|
| [GPT-6 Luna](https://developers.openai.com/api/docs/models/gpt-6-luna) | 7/7 | 8 | 11,602 | 2.74 s | $0.00265 |
| [GPT-6.1 Terra](https://developers.openai.com/api/docs/models/gpt-6.1-terra) | 7/7 | 7 | 8,390 | 4.08 s | $0.01534 |
| [GPT-6.3 Astra](https://developers.openai.com/api/docs/models/gpt-6.3-astra) | 7/7 | 7 | 8,551 | 5.72 s | $0.12652 |

Costs use reported usage and standard published text prices. The tests check selected table memberships, a separated note and three directed relationships. They do not validate every natural-language claim. The suite also covers sparse sheet corners and two tables spanning 112,776 populated cells in total.

On the Packing sheet A1:C8, D1:F4 and D5:F8 are independent. All models returned those boundaries. Luna attached the three fuel records to four orders in its summary. Terra attached shifts and fuel to orders without evidence of a shared key. Astra distinguished row alignment from an explicit key. This is one qualitative example and needs replication on real workbooks.

Try Luna for extracting source ranges. Require independent checks before using inferred joins. If those checks find an unsupported relationship or two plausible interpretations, escalate that question to Astra. Terra used the fewest tokens here. There was no demonstrated semantic gain over Luna sufficient to choose it by default.

## Reproduce

These commands make paid API calls on generated workbooks. Use a fresh output directory. The benchmark writes per-case raw responses, timing records and IR files there. The scoring script only reads existing results.

```sh
cargo build --release
BENCH_DIR=bench-results cargo test --release compare_models -- --ignored --nocapture
python3 scripts/score_models.py bench-results
```
