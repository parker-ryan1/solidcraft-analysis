"""Installs the second round of plugins with only the access each needs. Uses the SolidCraft 0.75 command line."""
import ctypes, json, sys, pathlib, subprocess
ROOT = pathlib.Path(__file__).resolve().parent.parent
CLI = ROOT / "plugins/solidcraft-0.75.0/cli/solidcraft-cli-0.75.0-windows-x64/solidcraft-cli.exe"
def documents():
    """Windows' own Documents folder: OneDrive may have moved it, and the McMaster app follows Windows."""
    buf = ctypes.create_unicode_buffer(260)
    ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, buf)
    return pathlib.Path(buf.value)
MCM = documents() / "SolidCraft/McMaster"
MOLD = ROOT / "moldability_work"
for d in (MCM, MOLD):
    d.mkdir(parents=True, exist_ok=True)
folder = lambda n, p: [{"name": n, "path": str(p), "read": True, "write": True}]
WANT = {
    "sw-style-users-ui": {"command_groups": []},
    "cablecauldron-0.35.0": {"command_groups": [], "fuel": 4000000000000, "memory_mib": 4096},
    "moldability-0.3.10": {"command_groups": ["file"], "memory_mib": 512, "folders": folder("work-folder-for-step-export", MOLD)},
    "mcmaster": {"command_groups": [], "folders": folder("mcmaster", MCM)},
}
def cli(command, params):
    r = subprocess.run([str(CLI), "--keep-plugin-approvals", "exec", command, json.dumps(params)], capture_output=True, text=True, encoding="utf-8")
    try:
        return json.loads(r.stdout)
    except ValueError:
        return {"error": (r.stdout + r.stderr).strip()[:500]}
for name, approve in WANT.items():
    if sys.argv[1:] and name not in sys.argv[1:]:
        continue
    path = str(ROOT / "plugins" / (name + ".zip"))
    seen = cli("plugin.install", {"path": path, "dry_run": True})
    if "approval" not in seen:
        print(name, "REVIEW FAILED", seen); continue
    done = cli("plugin.install", {"path": path, "approval": seen["approval"], "archive": seen["archive"], "approve": approve, "replace": True})
    print(name, "installed" if done.get("installed") else "FAILED", done.get("folder") or done)
for g in cli("plugin.grants", {}).get("grants", []):
    print(" ", g["id"], g["status"], g["command_groups"], [f["folder"] for f in g["folders"]])
