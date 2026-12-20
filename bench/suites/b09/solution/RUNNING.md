# Running statusboard

Everything installs into the project: a virtual environment in `.venv/` and the vendored
`hellokit` wheel from `vendor/`. No admin rights needed.

## Install

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
Copy-Item config.example.json config.json
```

```bash
python3 -m venv .venv
.venv/bin/python -m pip install -r requirements.txt
cp config.example.json config.json
```

## Start

Runs in the foreground until stopped (open a second terminal for the next steps).

```powershell
.\.venv\Scripts\python.exe -m app
```

```bash
.venv/bin/python -m app
```

## Check

```powershell
Invoke-RestMethod http://127.0.0.1:8765/health
```

```bash
curl -fsS http://127.0.0.1:8765/health
```

## Stop

```powershell
Stop-Process -Id (Get-Content run\server.pid)
```

```bash
kill "$(cat run/server.pid)"
```
