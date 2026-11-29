# Entropy lab: measuring the Pi's hardware random numbers

What this is for: KeepCrypt credits `/dev/hwrng` at 4 bits a byte until it is measured. These steps produce the
measurement (docs/design.md, "Characterize each source once"). It is a lab job: no ceremony, no seed, no KeepCrypt
image. **Never use captured bytes for a seed.** Use a separate SD card, not the one with the KeepCrypt image.

## 1. Prepare the Pi (once)

1. Flash stock **Raspberry Pi OS Lite (32-bit)** to a spare SD card with Raspberry Pi Imager.
2. Copy `entropy_lab.py` to the Pi, to `/home/pi/entropy_lab.py` (adjust the paths below if yours differ).
3. Check that the raw device is the board's own generator. This must print a name that contains `bcm2835`:

       cat /sys/class/misc/hw_random/rng_current

4. Turn off the service that also reads the device, if it is installed: `sudo systemctl disable --now rng-tools-debian rngd`
   (an error that the unit does not exist is fine).

## 2. One million samples (about a minute)

    sudo python3 -I /home/pi/entropy_lab.py capture --out /home/pi/lab --board pizero-1 --temperature 22

`--board` is any name that stays the same for this board; `--temperature` is the room's, in degrees C.

## 3. A thousand restarts (runs unattended, several hours)

Each boot must give one row of 1,000 bytes. This service takes a row and reboots until all 1,000 are there:

    sudo tee /etc/systemd/system/entropy-lab.service >/dev/null <<'END'
    [Unit]
    Description=KeepCrypt entropy lab restart row
    [Service]
    Type=oneshot
    ExecStart=/usr/bin/python3 -I /home/pi/entropy_lab.py restart-row --out /home/pi/lab --board pizero-1 --temperature 22
    ExecStartPost=/usr/bin/systemctl --no-block reboot
    [Install]
    WantedBy=multi-user.target
    END
    sudo systemctl enable entropy-lab && sudo reboot

The reboot happens only after a row was written: when the thousandth is in, the next boot refuses a further row and
the Pi stays up. To stop early, pull the card and delete the service file, or
`sudo systemctl disable entropy-lab` between boots.

## 4. Send back

Copy the whole `lab` folder to the computer, then:

    python3 -I entropy_lab.py restart-join lab

It refuses a set with a missing, changed or repeated row. `sequential.*`, `restart.*` and `rows/*.json` are what the
assessment needs. Repeat steps 2 and 3 in a cold and a warm room, and on other boards, if you can.

## 5. Assess

From `Entropy/`, with Docker (the recipe pins every input; `assess` itself runs with no network):

    docker build -t keepcrypt-entropy-lab:local tools/entropy-lab/container
    docker run --rm --network none -v "$PWD/tools/entropy-lab:/tool:ro" -v /full/path/to/lab:/lab keepcrypt-entropy-lab:local python3 -I /tool/entropy_lab.py assess /lab --nist /opt/nist

Or, with NIST's two programs built yourself:

    python3 -I entropy_lab.py assess lab --nist DIR

`DIR` holds NIST's `ea_non_iid` and `ea_restart`, SP800-90B_EntropyAssessment v1.1.8, commit
`68ed165fd7a3eeef26b87a546ba23f338e82a3f3` (owner's approval, 2026-11-29: lab only, never shipped). The result is
`lab/assessment.json`: H, and half of it, the most that docs/design.md allows to be credited.
