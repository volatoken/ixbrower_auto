# ixbrower_auto

`ixbrower_auto` là một tool orchestration viết bằng Rust để:

- kết nối iXBrowser Local API
- điều khiển browser qua shared dev-browser adapter
- phân tích DOM
- sinh execution plan
- chạy batch autofill theo CSV
- retry / healing locator
- analyze-only và fill-preview-no-submit

## Kiến trúc chính

- **Rust core**
  - orchestration
  - batch execution
  - iXBrowser API client
  - report / artifacts
- **Node adapter**
  - bridge tới `dev-browser`
  - attach browser session
  - analyze DOM
  - execute row steps

## Tính năng hiện có

- Official iXBrowser Local API integration
- `probe-ix`
- `live-once`
- `run` batch mode
- `resume-from-report`
- `analyze-only`
- `fill-preview-no-submit`
- multi-profile strategy
- worker-based concurrency
- per-row artifacts
- analysis notes output

## Yêu cầu

- Rust toolchain
- Node.js
- `dev-browser`
- iXBrowser đang cài và có profile sẵn

## Cài adapter

```powershell
npm install -g dev-browser
dev-browser install
cd .\adapter
node .\server.js
```

## Command nhanh

### Dry-run sample

```powershell
cargo run -- --csv .\examples\sample.csv
```

### Probe iXBrowser API

```powershell
cargo run -- --mode probe-ix --profile-id 115
```

### Live run một row

```powershell
cargo run -- --mode live-once --csv .\examples\live_once.csv --dry-run false --profile-id YOUR_IX_PROFILE_ID
```

### Batch run

```powershell
cargo run -- --mode run --csv .\examples\batch_live.csv --dry-run false --profile-id YOUR_IX_PROFILE_ID --close-profile-after-run
```

### Multi-profile + workers

```powershell
cargo run -- --mode run --csv .\examples\multi_profile_batch.csv --dry-run false --profile-ids 115,116 --profile-strategy round-robin --workers 2
```

### Resume failed rows

```powershell
cargo run -- --mode run --csv .\examples\batch_live.csv --dry-run false --resume-from-report .\runs\job_batch_live\report.json --profile-id 115
```

### Analyze-only trên URL thật

```powershell
cargo run -- --mode analyze-only --target-url "https://example.com/form" --profile-id YOUR_IX_PROFILE_ID
```

### Fill preview nhưng không submit

```powershell
cargo run -- --mode fill-preview-no-submit --target-url "https://example.com/form" --profile-id YOUR_IX_PROFILE_ID
```

## Profile strategy

- `auto`
- `fixed`
- `round-robin`
- `row-value`

## Artifacts

Các file output chính:

- `report.json`
- `schema.json`
- `execution_plan.json`
- `batch_summary.json`
- `analysis_notes.json`
- `rows/<row_id>/result.json`
- `rows/<row_id>/step_attempts.json`
- `rows/<row_id>/dom_snapshot.txt` khi fail
- `rows/<row_id>/page_html.html` khi fail

## Site profile JSON

Các field hỗ trợ:

- `name`
- `target_url`
- `stable_wait_selectors`
- `success_selectors`
- `error_selectors`

Xem ví dụ tại:

- `examples/site_profile.example.json`

## Ví dụ sample files

- `examples/sample.csv`
- `examples/live_once.csv`
- `examples/batch_live.csv`
- `examples/multi_profile_batch.csv`
- `examples/site_live.example.csv`
- `examples/site_profile.example.json`

## Lưu ý sử dụng

- Repo này ưu tiên automation có kiểm soát, debug, và artifact rõ ràng.
- Không nên commit:
  - `runs/`
  - `target/`
  - adapter runtime logs
- `.gitignore` đã chặn sẵn các thư mục/file local phổ biến.

## Trạng thái hiện tại

Đã verify:

- iXBrowser Local API thực tế
- shared dev-browser adapter
- batch live cơ bản
- resume flow
- analyze-only trên URL thật
- fill-preview-no-submit trên safe test page
