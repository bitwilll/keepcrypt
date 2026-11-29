# KeepCrypt-Entropy: phase-2 DIY hardware build

> **Buy now:** the motion sensor, the microphone amplifier, its converter, the header and wires. **Wait (M8b):** the Pi camera and the noise source; the firmware does not use them yet.

This is the build sheet for the optional phase-2 parts of the Raspberry Pi device: the external noise source
and the three uncredited extras (camera, microphone, motion sensor). The phase-1 device in
[pi-firmware.md](pi-firmware.md) works without any of them. Status: recommended parts, chosen in milestone M8
before any of them was on the bench; each line marked "to confirm on hardware" is checked when the parts arrive.

Nothing here can weaken a seed. The extras are mixed into the pool and credited zero bits
([design.md](design.md), "Entropy accounting"); the external noise source is credited only after lab data
backs its credit. All of them are off by default.

## What to buy

| Part | Recommended | Why this one |
| --- | --- | --- |
| Motion sensor | **GY-521 breakout (InvenSense MPU-6050)**, I2C address 0x68 | Sold everywhere for very little; 3-axis accelerometer and 3-axis gyroscope; read with plain I2C register reads, no kernel driver |
| Microphone | **Adafruit MAX4466 electret microphone amplifier (product 1063)** | An analog microphone with its amplifier on the board; runs from 3.3 V; output centred at half the supply |
| Converter for the microphone | **ADS1115 16-bit ADC breakout**, I2C address 0x48 (ADDR pin to GND) | Puts the microphone on the same two I2C wires as the motion sensor; 860 samples a second, 16 bits each |
| Camera | **Raspberry Pi Camera Module v1.3 (OV5647)** and a **Pi Zero camera cable** (22-pin to 15-pin) | The sensor the docs name; the Zero's connector is the narrow one, so the standard cable does not fit |
| Noise source | **Infinite Noise TRNG** (open hardware, USB) | Open schematic, layout and driver; read in raw mode |
| USB hub | A small unpowered USB 2.0 hub with a micro-USB OTG plug, 2 ports or more | The Zero has one data port; the noise source and the backup stick share it |
| Header | A 2x20 **stacking header** (extra-tall pins) | The display HAT covers all 40 pins; the tall pins let it sit on top while wires reach pins 1, 3, 5 and 9 |
| Wire | 4 female-to-female jumper wires per I2C board, or solder | |

### Why not an I2S microphone

Earlier drafts of the docs named an I2S MEMS microphone. It cannot be used with the display HAT. On the Pi
Zero's 40-pin header the I2S signals exist only on BCM 18, 19, 20 and 21, and the Waveshare HAT already uses
19 (joystick down), 20 (KEY2) and 21 (KEY1). An analog microphone through an I2C converter uses pins the HAT
leaves free, and it shares them with the motion sensor. 860 samples a second is far below audio quality; that
does not matter, because the microphone is an uncredited source of electrical noise, not a recorder.

## Wiring

Both I2C boards hang on the same four pins. Power the Pi off before wiring.

| Pi pin (physical) | Signal | GY-521 | ADS1115 | MAX4466 |
| --- | --- | --- | --- | --- |
| 1 | 3.3 V | VCC | VDD | VCC |
| 3 | SDA (BCM 2) | SDA | SDA | |
| 5 | SCL (BCM 3) | SCL | SCL | |
| 9 | GND | GND, AD0 | GND, ADDR | GND |
| | | | A0 | OUT |

- **3.3 V only.** Never connect either board's power or pull-ups to the Pi's 5 V pins: the I2C pins are not
  5 V tolerant.
- The Pi has its own pull-up resistors on pins 3 and 5; add none.
- GY-521: AD0 to GND gives address 0x68. Leave XDA, XCL and INT unconnected.
- ADS1115: ADDR to GND gives address 0x48. Leave A1 to A3 and ALERT unconnected.
- MAX4466: turn the gain trimmer on the back to its maximum (fully clockwise seen from the back; to confirm on
  hardware). More gain means more noise, which is what is wanted.
- Camera: lift the Zero's connector latch, slide the narrow end of the cable in with the contacts facing the
  board, press the latch down. **Cover the lens** with opaque tape: the firmware uses the sensor's dark noise,
  never a picture.
- Noise source: OTG plug of the hub into the Zero's inner micro-USB port (marked USB); the Infinite Noise and,
  when a backup is written, the USB stick go into the hub. Power still comes through the outer port (PWR).

## What the firmware does with each part

| Part | Read as | Fed to | Credit |
| --- | --- | --- | --- |
| GY-521 | 14 raw bytes a sample (acceleration, temperature, rotation), registers 0x3B to 0x48 | `add_extra(Motion)` | 0 |
| MAX4466 through ADS1115 | 2 raw bytes a sample, continuous mode, 860 samples a second | `add_extra(Microphone)` | 0 |
| Camera | Raw frames, lens covered | `add_extra(Camera)` | 0 |
| Infinite Noise | Raw bits before its whitening, health-tested like `/dev/hwrng` | The pool, as source 0x0003 | 0 until lab data; then half the measured min-entropy or less |

Rules that hold for every part:

- Each extra is switched on in Settings; off is the default. A part that is switched on but missing, unplugged
  or answering wrongly stops the session: the device never carries on with a silent substitute.
- Samples are read only before the commitment, go straight into the pool, and are never shown, stored or
  written to the stick.
- No sample count from an extra moves the progress bar. Only health-tested hardware random numbers and the
  dice do.

## Checking the wiring (bench image only)

The shipped image has no shell. The bench image (never shipped) reports which addresses answer on the I2C bus:
0x68 for the motion sensor and 0x48 for the converter. If one is missing, check its power and that SDA and SCL
are not swapped.
