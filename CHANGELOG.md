# Changelog

Changes to Keyways & Splines for SolidCraft will be documented in this file.

## 2026-12-30 (v0.2.0)
### Added 
- Edit / Resize Mode: Unified Create and Edit workflow under a single ribbon command.
- Smart Feature Selection: Automatically identifies existing keyways and splines either by clicking on a 3D face or by selecting the feature in the timeline panel.
- Axial Position Editing: Added support for modifying the distance from the shaft/bore end (offset) during edit operations (-1 keeps the original position, 0 moves it flush to the end).

### Changed
- Encoded feature parameters directly into timeline feature names (KW|...) to allow non-destructive parameter updates without external state files.

## 2026-12-29 (v0.1.0)
### Added
- Initial release for SolidCraft (commands@0.1).
- Automatic cylindrical face detection (nominal diameter, center axis, and hub vs. shaft detection).
- Parallel keyways according to DIN 6885-1 / ISO 773 (6 mm to 150 mm) with B-Rep end fillets (Form A and Form C).
- Triangular splines / serrations (DIN 5481) and parallel-sided rectangular splines (ISO 14 / DIN 5462) using circular patterns.
- Optional 3D printing clearance offset.
