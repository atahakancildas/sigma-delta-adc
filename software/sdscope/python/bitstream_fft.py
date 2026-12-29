"""
Sigma-delta bitstream -> FFT (noise shaping) and effective bits vs OSR.  EE301

Kullanim (once ikinci derece kaydi, sonra birinci derece kaydi):
    python bitstream_fft.py ikinci.sr birinci.sr
Tek kayit da olur:
    python bitstream_fft.py ikinci.sr
    python bitstream_fft.py --first birinci.sr

Girdi : PulseView kaydi (.sr, onerilen), PulseView CSV'si ya da Saleae CSV'si.
Kanal : D0 = saat (CLK), D1 = flip-flop'un Q cikisi. Baska kanalsa: --clk 2 --q 3
        Birinci derecede de ayni Q kablosu kullanilir; ters cevirmeyi kod yapar.
Cikti : bitstream_fft.png ve ekrana yazilan tablo.
Gerekli paketler: pip install numpy matplotlib
"""
import argparse
import configparser
import re
import sys
import zipfile

import numpy as np

FULL_SCALE = 5.0                    # display volts: 5000 counts = 5.000 V
OSRS = (16, 32, 64, 128, 256)


# ------------------------------------------------------------ reading files
def read_sr(path, clk, q):
    """PulseView / sigrok session file. Returns sample rate, clk, q arrays."""
    with zipfile.ZipFile(path) as z:
        meta = configparser.ConfigParser(strict=False)
        meta.read_string(z.read("metadata").decode())
        dev = meta["device 1"]
        num, unit = re.match(r"([\d.]+)\s*([kMG]?)Hz", dev["samplerate"]).groups()
        rate = float(num) * {"": 1, "k": 1e3, "M": 1e6, "G": 1e9}[unit]
        size = int(dev.get("unitsize", "1"))
        base = dev["capturefile"]
        parts = [n for n in z.namelist() if re.fullmatch(re.escape(base) + r"(-\d+)?", n)]
        parts.sort(key=lambda n: int(n[len(base) + 1:] or 0))
        raw = np.frombuffer(b"".join(z.read(n) for n in parts), np.uint8)
    raw = raw[: len(raw) // size * size].reshape(-1, size)
    return rate, *((raw[:, c // 8] >> (c % 8)) & 1 for c in (clk, q))


def read_csv(path, clk, q, rate):
    """PulseView CSV (one row per sample) or Saleae CSV (one row per change)."""
    skip, header, saleae = 0, "", False
    with open(path, encoding="utf-8-sig", errors="replace") as f:
        for line in f:
            m = re.search(r"samplerate:?\s*([\d.]+)\s*([kMG]?)(?:Hz)?\s*$", line, re.I)
            if m and rate is None:
                rate = float(m[1]) * {"": 1, "k": 1e3, "M": 1e6, "G": 1e9}[m[2]]
            if re.match(r"^\s*[-\d.]", line):
                break
            header = line
            skip += 1
    saleae = "time" in header.lower()
    cols = (0, clk + 1, q + 1) if saleae else (clk, q)
    kind = float if saleae else np.uint8
    data = np.loadtxt(path, delimiter=",", skiprows=skip, usecols=cols, dtype=kind,
                      encoding="utf-8-sig")
    if not saleae:
        if rate is None:
            sys.exit("CSV'de ornekleme hizi yok; --rate 1e6 gibi ekleyin.")
        return rate, data[:, 0], data[:, 1]
    # Put the change list back on a uniform grid.
    rate = rate or 1e6
    t = data[:, 0] - data[0, 0]
    idx = np.searchsorted(t, np.arange(int(t[-1] * rate)) / rate, "right") - 1
    return rate, data[idx, 1].astype(np.uint8), data[idx, 2].astype(np.uint8)


# ------------------------------------------------------------ bits from samples
def get_bits(path, order, args):
    read = read_sr if zipfile.is_zipfile(path) else read_csv
    extra = () if read is read_sr else (args.rate,)
    rate, c, q = read(path, args.clk, args.q, *extra)
    print(f"\n=== {path}  ({order}. derece) ===")
    if len(c) < 1000:
        sys.exit("Kayit cok kisa.")
    toggles = [int(np.count_nonzero(np.diff(x.astype(np.int8)))) for x in (c, q)]
    if min(toggles) == 0:
        sys.exit(f"Bir kanal hic degismiyor (saat: {toggles[0]}, Q: {toggles[1]} gecis). "
                 "Uclari, topragi ve kanal numaralarini kontrol edin.")
    if toggles[1] > toggles[0]:
        print("! Saat ve Q yer degismis gorunuyor; ikisini degistirdim.")
        c, q = q, c

    # Q changes on the rising clock edge, so it is steady at the falling edge.
    edge = np.flatnonzero((c[:-1] == 1) & (c[1:] == 0)) + 1
    period = np.median(np.diff(edge))
    keep = np.concatenate([[True], np.diff(edge) > 0.5 * period])
    if (~keep).any():
        print(f"! Saatte {np.count_nonzero(~keep)} sahte kenar atildi (toprak ucunu yaklastirin).")
        edge = edge[keep]
    gaps = np.count_nonzero(np.diff(edge) > 1.5 * period)
    if gaps:
        print(f"! Saatte {gaps} bosluk var; kayit guvenilmez, tekrar alin.")
    if period < 8:
        print("! Ornekleme hizi dusuk; 1 MHz ya da ustunu secin.")

    bits = q[edge].astype(float)
    if order == 1:                  # in first-order mode the density is on Q-bar
        bits = 1 - bits
    fclk = rate * (len(edge) - 1) / (edge[-1] - edge[0])
    volts = FULL_SCALE * bits
    print(f"Saat {fclk / 1e3:.2f} kHz, {len(bits)} bit, {len(bits) / fclk:.1f} s")
    print(f"Ortalama {volts.mean():.3f} V  (ekrandaki sayiyla ayni olmali)")
    if len(bits) < 100_000:
        print("! Kayit kisa; 10 saniye daha temiz sonuc verir.")
    return volts, edge / rate, fclk


# ------------------------------------------------------------ spectrum
def spectrum(volts, fclk):
    """Averaged Hann-window FFT. Returns f and PSD in dB relative to 1 V^2/Hz."""
    n = min(2 ** 15, 2 ** int(np.log2(len(volts) / 4)))
    win = np.hanning(n)
    starts = range(0, len(volts) - n + 1, n // 2)
    x = volts - volts.mean()
    p = np.mean([np.abs(np.fft.rfft(win * x[s:s + n])) ** 2 for s in starts], axis=0)
    p *= 2 / (fclk * np.sum(win ** 2))
    return np.fft.rfftfreq(n, 1 / fclk)[1:], p[1:]


def log_bins(f, p, per_decade=20):
    """Average power in equal steps on the log axis."""
    k = np.floor(np.log10(f) * per_decade).astype(int)
    ks = np.unique(k)
    return (np.array([f[k == i].mean() for i in ks]),
            np.array([p[k == i].mean() for i in ks]))


def slope(f, p, band):
    fb, pb = log_bins(f, p)
    m = (fb >= band[0]) & (fb <= band[1])
    return np.polyfit(np.log10(fb[m]), 10 * np.log10(pb[m]), 1)


# ------------------------------------------------------------ effective bits
def find_sine(volts, fclk):
    """Input sine frequency below 200 Hz, or None for a constant input."""
    f, p = spectrum(volts, fclk)
    low = (f > 5) & (f < 200)
    i = np.argmax(np.where(low, p, 0))
    # A real test sine is large; hum on a constant input stays below this.
    power = p[max(i - 2, 0):i + 3].sum() * (f[1] - f[0])
    return f[i] if power > 0.1 ** 2 / 2 else None


def fit_residual(t, y, f0):
    """Remove mean, slow drift and (if any) the sine; return the rms remainder."""
    u = (t - t.mean()) / np.ptp(t)

    def res(f):
        a = [np.ones_like(t), u]
        if f:
            a += [np.sin(2 * np.pi * f * t), np.cos(2 * np.pi * f * t)]
        a = np.column_stack(a)
        r = y - a @ np.linalg.lstsq(a, y, rcond=None)[0]
        return np.sqrt(np.sum(r ** 2) / (len(y) - a.shape[1]))

    if not f0:
        return res(None)
    step = 1 / np.ptp(t)            # refine the frequency around the FFT peak
    span = 2.0
    for _ in range(6):
        grid = f0 + np.linspace(-span, span, 41) * (step if span < 2 else 1)
        f0 = grid[np.argmin([res(f) for f in grid])]
        span = 1.0 if span == 2.0 else span / 10
    return res(f0)


def enob(volts, t, fclk):
    """sinc^3 filter + decimation at each OSR, then bits = log2(FS / (rms*sqrt(12)))."""
    f0 = find_sine(volts, fclk)
    print("Giris: " + (f"yaklasik {f0:.0f} Hz sinus" if f0 else "sabit gerilim"))
    out = []
    for osr in OSRS:
        h = np.ones(osr) / osr
        h = np.convolve(np.convolve(h, h), h)
        s = np.arange(0, len(volts) - len(h) + 1, osr)
        # Real edge times are used, so slow 555 drift does not blur the sine.
        y = np.array([h @ volts[i:i + len(h)] for i in s])
        ty = t[s + len(h) // 2]
        rms = fit_residual(ty, y, f0)
        out.append(np.log2(FULL_SCALE / (rms * np.sqrt(12))))
    return out


# ------------------------------------------------------------ main
def main():
    ap = argparse.ArgumentParser(description="Sigma-delta bitstream FFT")
    ap.add_argument("second", nargs="?", help="ikinci derece kaydi")
    ap.add_argument("first_pos", nargs="?", help="birinci derece kaydi")
    ap.add_argument("--first", help="yalniz birinci derece kaydi varsa")
    ap.add_argument("--clk", type=int, default=0, help="saat kanali (D0 -> 0)")
    ap.add_argument("--q", type=int, default=1, help="Q kanali (D1 -> 1)")
    ap.add_argument("--rate", type=float, help="CSV'de yoksa ornekleme hizi, Hz")
    ap.add_argument("--band", type=float, nargs=2, default=(400, 4000),
                    help="egimin olculdugu frekans araligi, Hz")
    ap.add_argument("--out", default="bitstream_fft.png")
    args = ap.parse_args()
    files = [(2, args.second), (1, args.first or args.first_pos)]
    files = [(o, p) for o, p in files if p]
    if not files:
        ap.error("en az bir kayit dosyasi verin")

    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    plt.rcParams.update({"font.size": 10, "axes.spines.top": False,
                         "axes.spines.right": False, "legend.frameon": False})
    fig, (a, b) = plt.subplots(1, 2, figsize=(10, 4.4), width_ratios=(1.5, 1),
                               layout="constrained")
    style = {1: ("#C55A11", "s", "First order"), 2: ("#1F4E79", "o", "Second order")}

    for order, path in files:
        color, marker, name = style[order]
        volts, t, fclk = get_bits(path, order, args)
        f, p = spectrum(volts, fclk)
        k, c0 = slope(f, p, args.band)
        bits = enob(volts, t, fclk)
        print(f"Gurultu egimi {k:.1f} dB/dekat  ({args.band[0]:.0f}-{args.band[1]:.0f} Hz; "
              f"ideal {20 * order})")
        print("OSR        " + "".join(f"{o:8d}" for o in OSRS))
        print("Etkin bit  " + "".join(f"{x:8.1f}" for x in bits))

        a.semilogx(f, 10 * np.log10(p), color=color, lw=0.5, alpha=0.3)
        fb, pb = log_bins(f, p)
        a.semilogx(fb, 10 * np.log10(pb), color=color, lw=1.8,
                   ls="-" if order == 2 else (0, (5, 1.5)),
                   label=f"{name}: {k:.0f} dB/decade")
        x = np.array(args.band)
        a.semilogx(x, k * np.log10(x) + c0, color="black", lw=1.2, ls=":",
                   label="Straight-line fit" if order == files[-1][0] else None)
        b.plot(OSRS, bits, color=color, marker=marker, label=name,
               ls="-" if order == 2 else (0, (5, 1.5)))

    a.set(xlabel="Frequency (Hz)", ylabel="Bitstream noise density (dB re 1 V²/Hz)",
          title="Spectrum of the measured bitstream")
    a.set_xlim(5, fclk / 2 * 1.1)
    a.grid(alpha=0.25)
    a.legend(loc="lower right", fontsize=9)
    b.set_xscale("log", base=2)
    b.set_xticks(OSRS, [str(o) for o in OSRS])
    b.set(xlabel="Oversampling ratio (OSR)", ylabel="Effective bits (5 V full scale)",
          title="Effective bits after a sinc³ filter")
    b.margins(0.08)
    b.grid(alpha=0.25)
    b.legend(loc="upper left", fontsize=9)
    fig.savefig(args.out, dpi=200)
    print(f"\nGrafik kaydedildi: {args.out}")


if __name__ == "__main__":
    main()
