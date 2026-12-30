# Keyways & Splines for SolidCraft

A native WebAssembly (WASM) plugin for **SolidCraft** that generates standardized parallel keyways and splined shafts/hubs directly on your 3D models.

## Features

* **Automatic Face Detection:** Select any cylindrical face (shaft or bore) before running the command to automatically detect the nominal diameter, center axis, axial start position, and feature type (hub vs. shaft).
* **Parallel Keyways (DIN 6885-1 / ISO 773):**
  * Automatic width (b), height (h), and depth (t₁ / t₂) lookup for diameters from `> 6 mm` to `150 mm`.
  
  <img src="images/1.png" alt="DIN 6885-1" width="700">
  
  * **Shaft keyways:** Milled slot geometry with real B-Rep end fillets (R = b/2). Supports **Form C** (open at the shaft end when `offset = 0`) and **Form A** (rounded on both ends when `offset > 0`).
  * **Hub / Bore keyways:** Through-cut broached keyways for gears, pulleys, and sleeves.
* **Triangular Splines / Serrations (DIN 5481):**
  * Configurable tooth count (Z), major/minor diameters, and tooth flank angle (60° standard or 90° fine).
  
  <img src="images/2.png" alt="DIN 5481" width="700">
  
* **Parallel-Sided Rectangular Splines (ISO 14 / DIN 5462):**
  * Built-in standard lookup table for light/medium series (or custom dimensions).
  * Cut using a single exact slot profile replicated via circular pattern to preserve clean B-Rep cylindrical surfaces.
  
  <img src="images/3.png" alt="DIN 5462" width="700">
  
* **3D Printing Clearance:** Optional radial/width clearance offset for tight or loose fits.

* **Edit / Resize Mode:** Modify existing keyways or splines non-destructively by selecting either a face in the 3D viewport or the feature directly in the timeline panel, then switching **Action** to **Edit / Resize**. You can update the diameter, cut length, clearance, or axial distance from the end (`0` moves it flush to the end, `-1` keeps the current offset).

## Installation

### From GitHub URL (Recommended)
1. Open **SolidCraft** and go to **Preferences › Plugins** (*File › Settings › Plugins…*).
2. Click **Install from URL…** and enter:
   ```text
   feveal/keyways
   ```

### From Release ZIP
1. Download `keyways-<version>.zip` from the [Releases](https://github.com) page.
2. In SolidCraft, open **Preferences › Plugins › Install plugin…** and select the downloaded `.zip` file.

## Usage

1. Activate the component containing your shaft or gear body.
2. *(Optional)* Click on the cylindrical face of the shaft or hole to auto-detect its diameter and center.
3. Launch **Keyway** from the ribbon or menu, adjust the parameters (length, distance from end, clearance, or spline type), and confirm.

### Editing an Existing Feature
1. Click on any face of the keyway/spline in the 3D viewport **or** select its operation in the timeline panel.
2. Open **Keyway**, switch **Action** to **Edit / Resize**, enter the updated dimensions (leave `0` or `-1` to keep existing values), and confirm.

## Building from Source

Requires Rust (`wasm32-unknown-unknown` target) and `wasm-tools`:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-tools
./build.sh
```

This generates `keyways-<version>.zip` ready to be installed in SolidCraft.

---

See [CHANGELOG.md](CHANGELOG.md) for version history.
