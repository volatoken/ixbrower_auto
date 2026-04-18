# ixbrower_auto dev-browser adapter

Start service:

```powershell
cd .\adapter
npm install -g dev-browser
dev-browser install
node .\server.js
```

Optional environment variables:

- `ADAPTER_HOST` default `127.0.0.1`
- `ADAPTER_PORT` default `8787`
- `DEV_BROWSER_BIN` default:
  - Windows: `%APPDATA%\\npm\\node_modules\\dev-browser\\bin\\dev-browser-windows-x64.exe`
  - Linux/macOS: `dev-browser`

Endpoints:

- `GET /health`
- `POST /connect`
- `POST /analyze_page`
- `POST /execute_row`
