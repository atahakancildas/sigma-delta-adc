<p align="center">
  <img src="images/banner.jpg" alt="The finished converter shows 2.508 for a 2.5 V input. 11.2 effective bits, 37 dB/decade noise shaping, largest error 8 mV from 1 to 4 V." width="100%">
</p>

<p align="center">
  <a href="https://sd-scope.vercel.app"><img src="https://img.shields.io/badge/live_demo-SD_Scope-e8833a" alt="Live demo"></a>
  <a href="report/EE301_SigmaDelta_ADC_Report.pdf"><img src="https://img.shields.io/badge/report-PDF-1f4e79" alt="Report"></a>
  <a href="ltspice/"><img src="https://img.shields.io/badge/simulation-LTspice-1f4e79" alt="LTspice"></a>
  <a href="software/sdscope/"><img src="https://img.shields.io/badge/software-Rust-1f4e79" alt="Rust"></a>
  <a href="https://github.com/atahakancildas/sigma-delta-adc/actions/workflows/sdscope.yml"><img src="https://github.com/atahakancildas/sigma-delta-adc/actions/workflows/sdscope.yml/badge.svg" alt="Tests"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-1f4e79" alt="MIT license"></a>
</p>

A voltmeter that contains its own analog-to-digital converter, soldered on two perfboards. A second-order sigma-delta modulator turns the input voltage into a stream of single bits at 51.6 kHz. Decade counters count the ones in 5000 clocks, and the count is the input in millivolts.

**[Open the live demo](https://sd-scope.vercel.app)** to explore real recordings of the board in the browser, or read the [report](report/EE301_SigmaDelta_ADC_Report.pdf).

## Results

| | Target | Measured |
|---|---|---|
| Input range | 0.75 to 4.25 V | **0.70 to 4.90 V** |
| Error, 1 to 4 V | ±10 mV | **+4 to +8 mV** |
| Effective bits at OSR 256, second order | 10 | **11.2** (30 Hz sine), 10.3 (constant input) |
| Noise slope, second order | 40 dB/decade | **37.2 dB/decade** (LTspice: 39.6) |
| Noise slope, first order | 20 dB/decade | **20.7 dB/decade** (LTspice: 20.5) |

OSR is the oversampling ratio, the number of bits that are averaged for one result. Above 4 V the largest error was +11 mV, at 4.10 V.

![Noise shaping and effective bits, measured on the board and in a loop model](measurements/noise_shaping.png)

Three jumpers switch the board between a first-order and a second-order loop, so both curves come from the same parts.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/block_diagram_dark.svg">
  <img src="images/block_diagram.svg" alt="Block diagram: input buffer, two integrators, comparator and flip-flop with two feedback paths, then counters, latches and the display" width="100%">
</picture>

1. **Two integrators** add up the difference between the input and the fed-back bit.
2. **A comparator and a flip-flop** decide once per clock whether the next bit is 1 or 0. The feedback makes the average of the bits equal to the input divided by 5 V.
3. **Counters** count the ones in 5000 clocks: 2.345 V gives 2345 ones.
4. **Latches and drivers** copy the finished count to the display, about ten times per second.

## Simulation and hardware

![Integrator outputs at 1, 2.5 and 4 V: LTspice above, oscilloscope below](images/integrators.png)

*Outputs of the two integrators at 1, 2.5 and 4 V. Top: LTspice. Bottom: oscilloscope, 20 µs and 0.5 V per division.*

The LTspice file contains the whole circuit as one drawing, from the supply to the four digits, so the simulated display can be read like the real one.

<a href="ltspice/EE301_SigmaDelta_as_built.pdf"><img src="images/schematic_analog.png" alt="Analog half of the LTspice schematic" width="100%"></a>

*The analog half. Click it for the complete schematic.*

## SD Scope, the analysis program

<a href="https://sd-scope.vercel.app"><img src="software/sdscope/docs/spectrum.png" alt="SD Scope with two recordings of the board" width="100%"></a>

One wire from the board to a cheap logic analyzer is enough. SD Scope recovers the clock from the recorded bits, then shows the noise spectrum, the rebuilt input signal and the effective bits, next to a simulator with adjustable part values. It is written in Rust and runs on the desktop and, from the same code, [in the browser](https://sd-scope.vercel.app). [More about it](software/sdscope/)

## The boards

| Analog board | Finished converter | Wiring |
|---|---|---|
| ![Analog board](images/analog_board.jpg) | ![Both boards stacked, the display shows 2.508](images/finished_board.jpg) | ![Wires between the boards](images/wiring_side.jpg) |

## What is in this repository

| Folder | Content |
|---|---|
| [`hardware/`](hardware/) | Schematic and pin-by-pin wiring tables |
| [`ltspice/`](ltspice/) | The circuit as designed and as built, with part models and results |
| [`measurements/`](measurements/) | Multimeter readings, oscilloscope photos and the recorded bitstreams |
| [`software/sdscope/`](software/sdscope/) | Source code of SD Scope |
| [`report/`](report/) | The project report |

## Try it yourself

- **Browser:** open [sd-scope.vercel.app](https://sd-scope.vercel.app). It starts with the recordings of the board.
- **Desktop:** run `cargo run --release` in `software/sdscope` and drop a file from `measurements/bitstreams/` on the window.
- **Simulation:** open `ltspice/EE301_SigmaDelta.asc` in LTspice 26 and press Run. `VIN`, `ORDER` and `R4` are in the `.param` line. One run takes about one to ten minutes, depending on the computer. For the 30 Hz runs, set the source `VTB2` to `SINE(2.5 1 30)`, use `.tran 0 2.1 0 0.5u` and save only `V(Q)` and `V(CLK)`.

## Next

A printed circuit board, and live measurement in SD Scope.

## Authors and license

Ata Hakan Çildaş and Süleyman Yiğit Dölek. Term project for EE301 Electronics 1 at Özyeğin University, December 2026.

The code and the circuit files are under the [MIT license](LICENSE). The report is not included in it. The IBM Plex fonts in SD Scope have their own [license](software/sdscope/assets/IBM-Plex-OFL.txt).
