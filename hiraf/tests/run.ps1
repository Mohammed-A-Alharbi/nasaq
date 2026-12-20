# Run the Hiraf capability script tests. Usage: hiraf\tests\run.ps1 [unittest args, e.g. -k Images]
# Uses $env:PYTHON if set, else python. Missing optional packages skip their tests.
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$py = if ($env:PYTHON) { $env:PYTHON } else { 'python' }
& $py -m unittest discover -s $here -t $here -v @args
exit $LASTEXITCODE
