"""Verify both the existing multipage route and the literal BAT's single-page output."""
import quality_v43_test as previous
from pathlib import Path
import tempfile

# previous imports and runs the original multpage native checks.
exact=Path("crates/print/src/spool/quality_native_558e_exact.ps1").read_text()
if "Microsoft Print to PDF" in previous.queues:
    with tempfile.TemporaryDirectory() as d:
        output=str(Path(d)/"exact.pdf")
        env=previous.env.copy()
        env.pop("Q42_TEST_OUTPUT",None)
        env.update(Q42_QUEUE="Microsoft Print to PDF",Q44_TEST_OUTPUT=output)
        result=previous.run(exact,env,pages=(0,))
        assert b"DONE 1" in result and b"ink=" in result
        assert Path(output).stat().st_size>1000
        # Inspect the actual virtual spool output; not merely the source.
        probe="""$a=Render-Page $doc 0 600
 try {
  if($doc.PageCount -ne 1){throw 'Expected one actual printed page'}
  if($a.GetPixel([int]($a.Width/2),[int]($a.Height/2)).R -gt 20){throw 'BAT spool output is blank'}
  [Console]::WriteLine('V44 exact BAT physical-content proxy OK')
 } finally {$a.Dispose()}"""
        script=previous.script
        assert b"V44 exact BAT physical-content proxy OK" in previous.run(script[:previous.pos]+probe+script[previous.end:],env,data=Path(output).read_bytes())
else:
    print("Virtual printer unavailable: exact BAT spool check cannot run.")
