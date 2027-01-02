# Tolerance Stack & ISO Fit Lab (`tolerance-fit`)

[![CI](https://github.com/Hainlein4711/solidcraft-tolerance-fit/actions/workflows/release.yml/badge.svg)](https://github.com/Hainlein4711/solidcraft-tolerance-fit/actions/workflows/release.yml)

Tolerance stack-up analysis, ISO 286 hole/shaft fit simulation, and calibrated clearance gauge generator for [SolidCraft](https://github.com/Hainlein/Solidcraft). Requires SolidCraft 0.80.0 or newer.

![Tolerance Stack & ISO Fit Lab](images/workshop-card.png)

## Demo

![Tolerance Stack & ISO Fit Lab Demo](images/demo.gif)

[Watch Full HD Demo (MP4)](images/demo.mp4)

## Tools

- **ISO 286 Fit Gauge & Pin** (`iso-fit-gauge`) — Computes min/max clearance in µm for `H7/g6`, `H7/h6`, `H7/k6`, `H7/p6`, and FDM fit classes live in the dialog and generates a matching gauge block and test pin.
- **1D Tolerance Stack-Up Check** (`stackup-check`) — Evaluates worst-case and 3-sigma RSS tolerance accumulation across 3 chained dimensions against a target envelope, and creates a stepped 3D tolerance stack bar.
- **5-Slot Clearance Gauge** (`print-clearance-comb`) — Generates a 5-hole stepped clearance gauge and reference peg, saving your calibrated starting clearance in `user-storage@0.1`.
- **Edit Last Tolerance** (`edit-last`) — Reopens the previous tolerance dialog with its saved parameters.
- **Replace Last Tolerance** (`replace-last`) — Takes back the last part and reopens its dialog, so the changed part takes its place.


## Replace the last part

**Edit Last Tolerance** makes another part and leaves the first one in the design. **Replace Last Tolerance** takes the first one back and then opens the dialog with its values.

- It works only directly after the part was made. If you changed anything in the design since, or closed and reopened it, nothing is taken back and the command says so.
- The part is gone while the dialog is open. If you cancel, Redo in SolidCraft brings it back.

## Works well with

- [FDM Toolkit](https://workshop.solidcraft.io/plugin/hainlein/fdm-toolkit)
- [Shaft Couplings & Hubs](https://workshop.solidcraft.io/plugin/hainlein/couplings)
- [Snap-Fits & Print Hinges](https://workshop.solidcraft.io/plugin/hainlein/snap-fits)

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
