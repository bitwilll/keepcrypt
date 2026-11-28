// The device module alone opens files, calls rppal and nix, and parks the thread; linux.rs alone
// imports the thread module, for park and sleep. The firmware process is one thread.
use std::fs::{self, File, OpenOptions};
use std::thread;
use std::os::unix::fs::OpenOptionsExt;
use nix::mount::{MntFlags, MsFlags};
use rppal::gpio::Gpio;
use rppal::i2c::{self, I2c};
let hwrng = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(paths::HWRNG)?;
let partition = File::open(paths::ROOT_PARTITION)?;
for entry in fs::read_dir(paths::SYS_BLOCK)? {
    let target = fs::read_link(entry?.path())?;
}
nix::mount::mount(Some(device), paths::USB_MOUNT, Some("vfat"), MsFlags::MS_RDONLY, None::<&str>)?;
let flags = MntFlags::from_bits(how.flags()).ok_or(Errno::EINVAL)?;
let gpio = Gpio::new()?;
let i2c = none.insert(I2c::with_bus(1).map_err(i2c_error)?);
fn i2c_error(error: i2c::Error) -> io::Error {}
thread::sleep(Duration::from_millis(u64::from(ms)));
loop {
    thread::park();
}
