# orders-pipeline

The daily orders pipeline. Python 3, standard library only.

```
python tools/step.py 1     # extract
python tools/step.py 2     # clean
python tools/step.py 3     # summary
python -m unittest discover -s tests -t .
```

Outputs and the run log go to `state/` (not committed).
