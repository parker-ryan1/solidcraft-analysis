"""Installs the reviewed SolidCraft plugin zips with exactly the access each one asks for."""
import json, pathlib, subprocess
ROOT = pathlib.Path(__file__).resolve().parent.parent
WANT = {
    "topopt-0.13.0": {"command_groups": ["file"], "fuel": 10000000000000, "memory_mib": 1024,
                      "folders": [{"name": "results", "path": str(ROOT / "topopt_results"), "read": True, "write": True}]},
    "gen-design-engine-0.26.0": {"command_groups": []},
    "sw2sc-0.19.1": {"command_groups": [], "memory_mib": 1024},
    "mechvane-bolted-0.2.1": {"command_groups": []},
    "mechvane-checks-0.2.1": {"command_groups": []},
}
def cli(command, params):
    r = subprocess.run(["solidcraft-cli", "--keep-plugin-approvals", "exec", command, json.dumps(params)],
                       capture_output=True, text=True, encoding="utf-8")
    try:
        return json.loads(r.stdout)
    except ValueError:
        return {"error": (r.stdout + r.stderr).strip()[:600]}
for name, approve in WANT.items():
    zip_path = str(ROOT / "plugins" / (name + ".zip"))
    review = cli("plugin.install", {"path": zip_path, "dry_run": True})
    if "approval" not in review:
        print(name, "REVIEW FAILED", review); continue
    done = cli("plugin.install", {"path": zip_path, "approval": review["approval"], "archive": review["archive"], "approve": approve})
    print(name, "installed" if done.get("installed") else "FAILED", done.get("folder") or done)
print(json.dumps(cli("plugin.grants", {}), indent=1)[:3000])
