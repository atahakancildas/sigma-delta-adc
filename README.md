# Second-order sigma-delta ADC on perfboard

A voltmeter-style analog-to-digital converter built from op-amps, a comparator and logic ICs, with **no ADC chip and no microcontroller**. A second-order sigma-delta modulator turns a 0–5 V input into a one-bit stream at 51.6 kHz. Decade counters count the ones in 5000 clocks, so a four-digit display shows the input directly in volts.

![Finished converter, showing 2.508 for a 2.5 V input](images/finished_board.jpg)

Term project for EE301 Electronics 1 at Özyeğin University, by Ata Hakan Çildaş and Süleyman Yiğit Dölek, December 2026.

## Measured results

| | Target | Measured |
|---|---|---|
| Input range | 0.75 to 4.25 V | 0.70 to 4.90 V |
| Error after calibration | ±10 mV | +4 to +8 mV from 1 to 4 V, +11 mV at 4.10 V |
| Noise slope, second order | 40 dB/decade | 37.2 dB/decade (39.6 in LTspice) |
| Noise slope, first order | 20 dB/decade | 20.7 dB/decade (20.5 in LTspice) |
| Effective bits at OSR 256, second order | 10 | 11.2 (30 Hz sine), 10.3 (constant input) |

![Noise shaping and effective bits, measured on the board and in the loop model](measurements/noise_shaping.png)

Three jumpers switch the same board between a first-order and a second-order loop, so both curves come from the same parts.

## How it works

1. **Two integrators** (LM358) add up the difference between the input and the fed-back bit.
2. **A comparator and a flip-flop** (LM393, 74HC74) decide once per clock whether the next bit is 1 or 0. The feedback makes the average of the bits equal to the input divided by 5 V.
3. **Counters** (CD4518) count the ones in 5000 clocks. 2.345 V gives 2345 ones.
4. **Latches and drivers** (CD4511) copy the finished count to the display, about ten times per second.

## What is in this repository

| Folder | Content |
|---|---|
| `hardware/` | Full schematic and pin-by-pin wiring tables |
| `ltspice/` | The complete circuit in LTspice, with the part models. `EE301_SigmaDelta.asc` is the design, `EE301_SigmaDelta_as_built.asc` is the circuit as built, with the clock pull-up and the two resistors that we soldered during debugging. `results/` holds the simulated readings, waveforms and spectra |
| `software/sdscope/` | ΣΔ Scope, a desktop and browser program in Rust that recovers the clock from a logic analyzer recording and shows the spectrum, the noise slope and the effective bits |
| `measurements/` | Multimeter readings, oscilloscope photos and the recorded bitstreams (`.sr` files for PulseView or ΣΔ Scope) |
| `report/` | The project report (PDF) |

## The analysis program

![ΣΔ Scope with recordings of the board](software/sdscope/docs/spectrum.png)

ΣΔ Scope opens the recorded bits and shows the noise spectrum, the rebuilt input signal, a simulator of the loop with adjustable part values, and the accuracy of the display. It runs on the desktop, and the same code runs in the browser as WebAssembly.

**[Try it in the browser](https://sd-scope.vercel.app)**, with the recordings of our board already loaded.

## The most useful mistake

The first version read 1.561 V at 1.502 V and was almost right at 1.003 V. The simulation did not show this. The cause was the output stage of the LM358, which stops for about 4 µs whenever its output current changes direction. One 2 kΩ resistor from the output of the first integrator to ground removed the error. The report explains how we found it.

## Trying it

- **Simulation:** open `ltspice/EE301_SigmaDelta.asc` in LTspice 26 and press Run. `ORDER`, `VIN` and `R4` are in the `.param` line. One run simulates 200 ms and takes several minutes.
- **Analysis program:** in `software/sdscope`, run `cargo run --release` and drop a file from `measurements/bitstreams/` on the window.

## Next

A printed circuit board, and live measurement in ΣΔ Scope.

## License

MIT, see [LICENSE](LICENSE). The IBM Plex fonts in `software/sdscope/assets/` are under the SIL Open Font License, and the report in `report/` is not covered by the MIT license.
