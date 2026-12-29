<div align="center">

# Second-order ΣΔ ADC on perfboard

**A voltmeter built from op-amps, a comparator and logic ICs.**<br>No ADC chip. No microcontroller.

[![Live demo](https://img.shields.io/badge/live_demo-sd--scope.vercel.app-3b82f6)](https://sd-scope.vercel.app) [![Tests](https://github.com/atahakancildas/sigma-delta-adc/actions/workflows/sdscope.yml/badge.svg)](https://github.com/atahakancildas/sigma-delta-adc/actions/workflows/sdscope.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-64748b)](LICENSE)

<img src="images/finished_board.jpg" width="560" alt="Finished converter, showing 2.508 for a 2.5 V input">

[**Try the demo**](https://sd-scope.vercel.app) · [Report](report/EE301_SigmaDelta_ADC_Report.pdf) · [Schematic](hardware/EE301_SigmaDelta_Full_Schematic.pdf) · [Measurements](measurements)

</div>

A second-order sigma-delta modulator turns a 0–5 V input into a stream of single bits at 51.6 kHz. Decade counters count the ones in 5000 clocks, so the four digits show the input directly in volts: 2.345 V gives 2345 ones.

## How it works

```mermaid
flowchart LR
    VIN([Input]) --> I1[Integrator 1<br>LM358]
    I1 --> I2[Integrator 2<br>LM358]
    I2 --> C[Comparator<br>LM393]
    C --> FF[Flip-flop<br>74HC74]
    CLK([Clock 51.6 kHz<br>LM555]) --> FF
    FF -- outer feedback --> I1
    FF -- inner feedback --> I2
    FF -- bitstream --> CNT[Counters<br>CD4518]
    CNT --> LAT[Latch and driver<br>CD4511]
    LAT --> DISP([4-digit display])
```

1. **Two integrators** add up the difference between the input and the fed-back bit.
2. **A comparator and a flip-flop** decide once per clock whether the next bit is 1 or 0. The feedback makes the average of the bits equal to the input divided by 5 V.
3. **Counters** count the ones in 5000 clocks.
4. **Latches and drivers** copy the finished count to the display, about ten times per second.

Three jumpers switch the same board between a first-order and a second-order loop, so both can be compared with the same parts.

## Results

| | Target | Measured |
|:--|:--|:--|
| Input range | 0.75 to 4.25 V | **0.70 to 4.90 V** |
| Error after calibration | ±10 mV | **+4 to +8 mV** from 1 to 4 V, +11 mV at 4.10 V |
| Noise slope, second order | 40 dB/decade | **37.2 dB/decade** (39.6 in LTspice) |
| Noise slope, first order | 20 dB/decade | **20.7 dB/decade** (20.5 in LTspice) |
| Effective bits at OSR 256, second order | 10 | **11.2** with a 30 Hz sine, 10.3 with a constant input |

![Noise shaping and effective bits, measured on the board and in the loop model](measurements/noise_shaping.png)

<div align="center">
<table>
<tr>
<td><img src="measurements/oscilloscope/scope_1V.jpg" alt="Integrator outputs at 1 V"></td>
<td><img src="measurements/oscilloscope/scope_2V5.jpg" alt="Integrator outputs at 2.5 V"></td>
<td><img src="measurements/oscilloscope/scope_4V.jpg" alt="Integrator outputs at 4 V"></td>
</tr>
<tr>
<td align="center">1 V input</td>
<td align="center">2.5 V input</td>
<td align="center">4 V input</td>
</tr>
</table>
<sub>Outputs of the first (yellow) and second (green) integrator on the oscilloscope</sub>
</div>

## ΣΔ Scope, the analysis program

ΣΔ Scope reads the bitstream from a logic analyzer recording, recovers the clock and shows the noise spectrum, the rebuilt input signal and the effective bits. It also has a simulator of the loop with adjustable part values. It is written in Rust and runs on the desktop and, as WebAssembly, in the browser.

**[Open it in the browser](https://sd-scope.vercel.app)**, with the recordings of our board already loaded.

| Spectrum | Rebuilt signal |
|:--:|:--:|
| ![Spectrum page with recordings of the board](software/sdscope/docs/spectrum.png) | ![Signal page with the rebuilt 30 Hz sine](software/sdscope/docs/signal.png) |

## The build

| Analog board | Wiring between the boards |
|:--:|:--:|
| ![Analog board with modulator, clock and supply](images/analog_board.jpg) | ![Wiring side of the two stacked boards](images/wiring_side.jpg) |

## Try it yourself

**Simulate the circuit.** Open [`ltspice/EE301_SigmaDelta.asc`](ltspice/EE301_SigmaDelta.asc) in LTspice 26 and press Run. `ORDER`, `VIN` and `R4` are in the `.param` line. One run covers 200 ms and takes a few minutes.

**Run the analysis program.** With [Rust](https://rustup.rs) installed:

```sh
cd software/sdscope
cargo run --release
```

Then drop a file from `measurements/bitstreams/` on the window.

## Repository

| Folder | Content |
|:--|:--|
| [`hardware/`](hardware) | Full schematic and pin-by-pin wiring tables |
| [`ltspice/`](ltspice) | Complete circuit and part models, as designed and as built, with the simulation results |
| [`measurements/`](measurements) | Multimeter readings, oscilloscope photos and recorded bitstreams |
| [`software/sdscope/`](software/sdscope) | Source of ΣΔ Scope |
| [`report/`](report) | Project report (PDF) |

**Next:** a printed circuit board, and live measurement in ΣΔ Scope.

## Authors and license

Ata Hakan Çildaş and Süleyman Yiğit Dölek. Term project for EE301 Electronics 1, Özyeğin University, December 2026.

[MIT](LICENSE). The IBM Plex fonts in `software/sdscope/assets/` are under the SIL Open Font License, and the report in `report/` is not covered by the MIT license.
