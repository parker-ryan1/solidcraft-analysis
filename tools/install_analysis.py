"""Zips the built add-on (out/solidcraft-analysis) and installs it in SolidCraft."""
import json, pathlib, subprocess, zipfile
ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC, ZIP, STUDIES = ROOT / "out" / "solidcraft-analysis", ROOT / "out" / "solidcraft-analysis.zip", ROOT / "studies"
STUDIES.mkdir(exist_ok=True)
with zipfile.ZipFile(ZIP, "w", zipfile.ZIP_DEFLATED) as z:
    for name in ("plugin.json", "plugin.wasm"):
        z.write(SRC / name, name)
def install(extra):
    r = subprocess.run(["solidcraft-cli", "--keep-plugin-approvals", "exec", "plugin.install", json.dumps({"path": str(ZIP), "replace": True, **extra})],
                       capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        raise SystemExit(r.stderr or r.stdout)
    return json.loads(r.stdout)
seen = install({"dry_run": True})
done = install({"approval": seen["approval"], "archive": seen["archive"], "approve": {"command_groups": ["file"],
    "folders": [{"name": "studies", "path": str(STUDIES), "read": True, "write": True}]}})
print("Installed in", done.get("folder"))
