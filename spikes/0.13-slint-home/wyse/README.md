# Spike 0.13 on the Wyse

The test folder `Tenfoot-Slint-Test` (made on the build laptop; built with the C runtime built in, so no
Visual C++ redistributable is needed) holds both builds, these scripts, `themes/default`, the Living
Room skin and focus shadow, and this spike's `skins/` and `packs/`.

1. `1-look-around-software.cmd`: look and move around (software drawing). Alt+F4 closes.
2. `2-look-around-opengl.cmd`: the same with OpenGL on the graphics card.
3. `3-measure-all.cmd`: memory, start-up and focus-move cost for both, full and Lite, into
   `results-wyse.txt`. The program moves the focus itself; no keys are sent to Windows.

`measure.ps1 -LaptopCheck` runs only the software build in a small window: the one form allowed on the
build laptop (CONTRIBUTING.md, "Safety on the build laptop").
