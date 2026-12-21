# Export formats

The `export` command must support `--format csv|json|xlsx`. JSON is an array of objects with the
CSV headers as keys. XLSX has one sheet named "records" and bold headers. Dates are ISO 8601 in all
formats. The default stays CSV so existing scripts keep working.
