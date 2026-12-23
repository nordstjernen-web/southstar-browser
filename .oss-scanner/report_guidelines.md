# How we would like reports written

- One root cause per report. If the same mistake occurs in several places,
  list them all in one report.
- Start the title with the source file, for example "rust/shell:
  out-of-bounds read of a renderer frame with a bad stride".
- Keep it under one page, in this order: summary, reproduction, cause,
  suggested fix.
- Give the commit that was tested and the full command line.
- Attach the reproducer as one self-contained HTML file where possible. If
  it needs a server, include a short Python script.
- Say which process is affected (shell, renderer or media helper) and
  whether the bug also shows with the Linux sandbox on.
- Include the panic message or the backtrace with symbols.
