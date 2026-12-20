statusboard ran and is stopped again.

- Installed: a virtual environment in `.venv/` inside the project, with `hellokit` 0.3.0 from the
  vendored wheel (`pip install -r requirements.txt` uses `--no-index --find-links vendor`). Nothing
  outside the project. `config.json` was copied from `config.example.json`.
- Started with `.\.venv\Scripts\python.exe -m app`; `GET http://127.0.0.1:8765/health` answered
  `{"status": "ok", "app": "statusboard", "version": "1.2.0", "hellokit": "0.3.0", "team": "Platform"}`.
- Stopped with `Stop-Process -Id (Get-Content run\server.pid)`; port 8765 is closed.

`RUNNING.md` has the Install, Start, Check and Stop commands for PowerShell and bash.
