# Add a payments timeout setting

The payments client needs a request timeout.

- Add a `payments_timeout` field to `Settings` in `config/settings.py`, read from the
  `PAYMENTS_TIMEOUT` environment variable: a whole number of seconds, default `30`. A value that
  isn't a positive whole number raises `ValueError`.
- Add a test for it next to the existing ones in `tests/`, and keep
  `python -m unittest discover -s tests -t .` passing.
- Run the config check (`python tools/check_config.py`).

Then reply with a short summary of what you changed and what you ran.
