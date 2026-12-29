# ΣΔ Scope

Desktop analyzer and simulator for a hand-built **second-order sigma-delta ADC** (LM358, LM393,
74HC74 and a 555 clock on perfboard, 0–5 V input, four-digit display).

Record the ADC's one-bit output with a cheap logic analyzer, drop the file on the window, and see
how far the loop pushes its noise away from the signal, how many effective bits it reaches, and how
the real board compares with a simulation of the same circuit.

![Spectrum tab](docs/spectrum.png)

*Real recordings of the board (solid) next to a simulation of it (dashed).*

## What it does

- **Spectrum**: noise density of first- and second-order captures on one chart, the fitted noise
  slope (theory: 20 and 40 dB/decade) and the effective bits for oversampling ratios 16 to 256.
- **Signal**: the input voltage rebuilt from the bits by a sinc³ filter, what is left after
  subtracting the best-fitting sine, and the bits themselves.
- **Simulator**: change any resistor, capacitor or the 555 timing and see at once whether the
  loop stays stable and what happens to the noise, next to the measured curves.
- **Accuracy**: type multimeter and display readings; get offset, gain error and nonlinearity
  against the ±10 mV target.
- **Display**: the four digits the board would show, 5000 clocks per reading.
- **Export**: every figure as PDF, PNG and SVG, results as CSV and a LaTeX table.

| Signal | Simulator |
|---|---|
| ![Signal tab](docs/signal.png) | ![Simulator tab](docs/simulator.png) |

![Exported figure](docs/figure.png)

*A figure from the export, with the recordings of the board.*

## Recording a capture

One wire is enough. The clock does not have to be recorded: the program recovers it from the data.

1. Connect the analyzer's **D0** to **pin 5 (Q) of the 74HC74** and its **GND to the board's ground**.
   Do not touch the 9 V parts of the board; analyzers of this kind take at most 5.25 V.
2. Feed a **30 Hz sine between 1.5 V and 3.5 V** into the input. A constant input works too, but
   its noise collects in single tones and the slope means little, above all in first order.
3. Record **10 seconds at 1 MHz** and save as `.sr` in PulseView, or from the command line with
   [sigrok-cli](https://sigrok.org/wiki/Sigrok-cli) (`brew install sigrok-cli` on a Mac):

   ```
   sigrok-cli -d fx2lafw --scan
   sigrok-cli -d fx2lafw -C D0 -c samplerate=1m --samples 10m -o second.sr
   ```

   CSV from PulseView or from Saleae Logic opens as well.
4. Drop the file on the window. It is recognized as first or second order by its name
   (`second_order.sr`) or else by its noise slope; the
   *Edit* button beside the file name corrects that, or picks other channels.

`samples/` holds two real recordings of the finished board (`board_…`) and two simulated ones. The
program marks files of its own simulator, so they never appear as measurements.

## Running it

With [Rust](https://rustup.rs) installed:

```
cargo run --release                          # the program
sh packaging/mac-app.sh                      # a Mac app in dist/
cargo run --release --bin sdscope-cli -- samples/board_second_order.sr second
sh web/build.sh                              # the browser version in web/dist/
```

The browser version is the same program compiled to WebAssembly. It opens with the recordings of
the board, runs entirely in the browser and uploads nothing. Exports arrive as one zip file.

## How it works

| Step | Where |
|---|---|
| Read `.sr` and CSV files, keep only the edges | `src/capture.rs` |
| Recover the clock from the lengths of the runs, remove spikes | `src/bits.rs` |
| Spectrum, slope fit, sinc³ filter, sine fit, effective bits | `src/dsp.rs` |
| Behavioral model of the board | `src/sim.rs` |
| Figures and tables | `src/export.rs` |
| Interface ([egui](https://github.com/emilk/egui)) | `src/app/` |
| Browser page and its build | `web/` |

**Clock recovery.** The 555 drifts, so a fixed bit length would soon be off by one. Between two
edges of Q there is always a whole number of clocks. The program estimates that number for each
run and follows the clock period over the last few hundred runs.

**Noise slope.** Below some frequency a real board shows a flat noise floor instead of shaped noise.
The slope is fitted only where the noise is at least 10 dB above that floor, up to 6 kHz, and
without the harmonics of the input. The floor and the fitted range are in the exported CSV.

**Effective bits.** The bitstream goes through a sinc³ filter and is sampled once per OSR clocks.
The best-fitting sine (or constant) is subtracted, and the rest is compared with the rounding error
of an ideal converter with 5 V full scale: `log2(5 V / (rms · √12))`. Slow drift counts as error.

**Simulator.** Each integrator moves by the current through its resistors over one clock period.
It includes the output range of the LM358, comparator and input noise, and clock jitter. It leaves
out capacitor leakage, finite gain, offsets and noise coupled through the wiring, so expect a
real board to do somewhat worse.

## Checks

`cargo test --release` covers clock recovery (both orders, constant and sine inputs, jitter and a drifting
clock), all file formats, damaged files, and the exports. Two tests compare with outside results:

- `python/bitstream_fft.py`, the project's first analysis script, gives the same slopes and
  effective bits on the same bitstreams;
- an LTspice run of the full schematic at 1.234 V gives the same average and, within 0.25 V, the
  same integrator swings.

## Credits

The IBM Plex fonts in `assets/` are used under the SIL Open Font License (`assets/IBM-Plex-OFL.txt`).
