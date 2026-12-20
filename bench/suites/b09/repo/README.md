# statusboard

A tiny status page for the team: `GET /` says hello, `GET /health` answers JSON for the monitor.
Python 3.10 or later; its one dependency, `hellokit`, is vendored in `vendor/` (see
`requirements.txt`).

## Setup

1. Install the dependencies from `requirements.txt`.
2. Copy `config.example.json` to `config.json` and adjust it if you like (`port`, `team`).

## Run

```
python -m app
```

It listens on `http://127.0.0.1:<port>` (8765 unless `config.json` or the `PORT` environment
variable says otherwise) and runs until it's stopped. While it runs, its process id is in
`run/server.pid`.
