# Analysis for SolidCraft

Works out how much a part bends, how hard it is stressed, when it shakes or buckles, and how hot it gets, from inside SolidCraft.

The solving is done by [FieldCraft](https://github.com/tangency-labs/fieldcraft), a free engineering solver from the makers of SolidCraft. This folder holds the Rust add-on that links the two.

**The results are estimates. Do not rely on them alone where someone could get hurt.**

![Stress on a test bracket](docs/example-stress.png)

## Using it

1. Double-click `start-analysis.cmd` and leave its window open. SolidCraft add-ons may not start programs, so this window does the solving.
2. Restart SolidCraft once so it sees the new add-ons. Open your part.
3. Open **Plugins** and choose **Stress study**, **Vibration study**, **Buckling study** or **Heat study**.
4. Pick the faces that are held, the faces that are loaded, how big the load is, and the material.
5. Wait for the window to print the answer (about 10 to 60 seconds for a small part), then choose **Show results**.

You get a coloured copy of the part, blue lowest and red highest. Each colour is a separate body named with its range, so the browser list is the colour key. The numbers appear in the **Analysis** panel. Undo removes the coloured copy and brings your part back.

Each study also leaves files in `studies`: `.txt` (the answer), `.png` (a picture) and `.fc` (opens in FieldCraft for a closer look). They are never deleted for you; clear the folder when it gets big.

### Reading the answer

- **Estimated margin** is the strength divided by the highest stress. Under 1 means the study expects it to bend for good or break.
- **Change on the finer mesh** compares two solves. Above about 5 %, do not trust the highest stress; the report says what to do.
- Movement is drawn larger than life. The report says by how much.

### Materials

Steels, stainless, aluminium, copper, brass, titanium and five Phrozen resins. Every report states where its values came from. Resin stiffness and strength come from Phrozen's sheets (low end of the range). Their other values are assumed. **Printed parts vary a lot with curing, print direction and age, so test a real piece.**

To add your own, put `my_materials.json` in `studies` and type its `id` under **Other material**:

```json
[{"id": "my-resin", "name": "My resin", "family": "resin", "young": 2200, "poisson": 0.38, "density": 1.15,
  "strength": 40, "conductivity": 0.2, "specific_heat": 1400, "expansion": 9e-5, "source": "maker's data sheet"}]
```

Units: MPa, g/cm³, W/(m·K), J/(kg·K), 1/K. `family` is `steel`, `aluminium`, `resin` or `other`.

## What works, compared with SolidWorks Simulation

This is not the whole of SolidWorks Simulation.

| Study | State |
|---|---|
| Stress, bending, margin, support forces | Works, checked |
| Force, pressure, own weight | Works, checked |
| Vibration frequencies | Works, checked |
| Buckling | Works, checked |
| Heat: settled or warming up, heated faces, fixed temperatures, air cooling | Works, checked |
| Stress caused by heat | Works, checked |
| Fatigue | Rough: one rule-of-thumb figure for steel and aluminium, load going from zero to full |
| Assemblies and parts touching | Not in the add-on. One body per study. FieldCraft has it, partly finished |
| Permanent bending, large movement, rubber | Not in the add-on. FieldCraft has it |
| Drop test | Not in the add-on. FieldCraft has it |
| Air and liquid flow | Not in the add-on. FieldCraft has it |
| Bolts, welds, thin-shell and beam models, supports that slide | Not in the add-on |

"FieldCraft has it" is from FieldCraft's own documentation. Those parts have not been tested here.

## How it was checked

Each check builds a part in SolidCraft, sends it through the whole chain and compares with the textbook formula.

| Check | Error |
|---|---|
| Bar pulled: stretch, stress, support force | 0.00 % |
| Cantilever droop on a 10 / 5 / 2.5 mm mesh | -0.68 / -0.44 / -0.32 % |
| Cantilever stress at mid-length | +0.06 % |
| Plate with a hole, peak stress | +0.89 % |
| Bar hanging under its own weight | 0.00 % |
| Bending frequency, first / second | +0.14 / -0.99 % |
| Buckling load of a column | +0.13 % |
| Heat through a bar, and with air cooling | 0.00 % |
| Warming up for 60 s | -0.12 % |
| Heated bar between two walls | 0.00 % |

These are simple shapes. A real part is less exact, mostly because loads, supports and materials are never known perfectly. The hole check uses a material with no sideways squeeze, because the formula is for a thin sheet; with ordinary steel the middle of a thick plate is about 3 % higher, which is real.

All five studies were also run through the installed add-on on a test bracket. That was done without the SolidCraft window, so the forms and the panel have not been seen on screen yet.

## The other plugins

| Plugin | For | State |
|---|---|---|
| TopOpt 0.13.0 | Removes material a part does not need | Installed; picking a body works, no full optimisation run |
| Generative Design Engine 0.26.0 | Lightweight plates and brackets | Installed; its material report runs |
| Mechvane Checks and Bolted 0.2.1 | Design checks, bolted joints | Installed; the checks run |
| sw2sc 0.19.1 | Opens SolidWorks files | Installed; no SolidWorks file here to try |
| Oficina CAM 0.99.0 | Toolpaths for a CNC machine | Installer downloaded to `plugins`, not run. It is a separate app and is not digitally signed, so Windows may warn |
| EasyPDM 26.12.24 | File versions and part numbers | Add-on downloaded, not installed. It needs its own server, database and login |

TopOpt may only use the folder `topopt_results`, and Analysis only `studies`. None of them may use the network.

### Added on 2026-12-28, with the move to SolidCraft 0.75

| Plugin | For | State |
|---|---|---|
| SW-Style Users UI 0.1.1 | SolidWorks look, mouse and shortcuts | Installed. Needs SolidCraft 0.71 or newer. Import its settings profile once: Preferences, General, Settings profiles, Import, `plugins/sw-style-users-ui.profile.json`, then Apply |
| CableCauldron 0.35.0 | Wires and cables | Installed; its samples ran on 0.75, headless. Allowed up to 4 GB of memory, as it asks |
| Moldability 0.3.10 | Mold and draft checks | Installed; its check ran on 0.75, headless. Its work folder is `moldability_work` |
| McMaster 0.3.1 | Ready-made parts | Installed 2026-12-28 with its app, which is not digitally signed and starts with Windows. Parts go to `SolidCraft/McMaster` in the Windows Documents folder (inside OneDrive here). Inserting needs Preferences, Assistant, Agents through MCP, Let AI agents connect |

SolidCraft 0.75 is installed. All four study kinds ran through the add-on on it, headless. A buckling study is stopped after 3 minutes, because a load that pulls has no buckling answer; other studies after 30. `backup-before-0.75` holds copies of the settings, plugins and `plane2` designs from before.

## Building it again

Needs Rust with the `wasm32-unknown-unknown` target.

```powershell
cargo build --release
```
```powershell
cargo run -p xtask
```
```powershell
python tools/install_analysis.py
```

`cargo test --release` repeats the checks above in about a minute. FieldCraft is expected in `fieldcraft/app`; set `FIELDCRAFT_CLI` if it is somewhere else. FieldCraft's usage reporting is switched off for everything the add-on runs; opening the FieldCraft app yourself follows the app's own setting.

FieldCraft 0.11.0 cannot open files saved by SolidCraft 0.70 directly, so the add-on sends a STEP copy and finds each picked face again by its position and area.

## About this copy

Only the add-on's own code is here. FieldCraft, the built plugins and study results are left out: build them yourself with the steps above. FieldCraft and SolidCraft have their own terms.

## Licence

No licence has been chosen yet. You can view this, but copying or reusing it needs the owner's permission.
