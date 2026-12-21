# Shop API rules
- Python 3.12, standard library HTTP server, no frameworks.
- Tests: `python -m unittest discover -s tests`.
- Handlers live in `shop/handlers/`, one module per resource. Errors are JSON `{"error": "..."}`.
