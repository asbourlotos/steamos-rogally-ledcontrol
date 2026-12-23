//! Independently encoded documented ASUS lighting reports. No firmware writes or
//! arbitrary command interface. Raw support is opt-in and restricted to the
//! original Ally and Ally X with the expected Aura HID descriptor.
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
use std::{fs, path::PathBuf};

pub struct HidDevice {
    pub path: PathBuf,
}

fn read_num(b: &[u8]) -> u32 {
    b.iter()
        .enumerate()
        .fold(0, |acc, (i, x)| acc | ((*x as u32) << (8 * i)))
}
// Require the Aura usage, and a 16-byte feature payload with report ID 0x5d.
// Fail closed on malformed or unsupported descriptors.
fn aura_descriptor(d: &[u8]) -> bool {
    let (
        mut i,
        mut page,
        mut usage,
        mut id,
        mut size,
        mut count,
        mut depth,
        mut aura,
        mut has_aura,
        mut bits,
    ) = (0, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, false, false, 0u32);
    while i < d.len() {
        let p = d[i];
        i += 1;
        if p == 0xfe {
            return false;
        }
        let n = match p & 3 {
            3 => 4,
            x => x as usize,
        };
        if i + n > d.len() {
            return false;
        }
        let v = read_num(&d[i..i + n]);
        i += n;
        match p & 0xfc {
            0x04 => page = v,
            0x08 => usage = v,
            0x74 => size = v,
            0x84 => id = v,
            0x94 => count = v,
            0xa4 | 0xb4 => return false, // unexpected push/pop, no guesswork
            0xa0 => {
                if depth == 0 {
                    aura = (page == 0xff31 && usage == 0x79) || usage == 0xff310079;
                    has_aura |= aura;
                }
                depth += 1;
                usage = 0;
            }
            0xc0 => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
                if depth == 0 {
                    aura = false;
                }
                usage = 0;
            }
            0xb0 => {
                if aura && id == 0x5d {
                    let Some(b) = size.checked_mul(count).and_then(|b| bits.checked_add(b)) else {
                        return false;
                    };
                    bits = b;
                }
                usage = 0;
            }
            x if x & 0x0c == 0 => usage = 0,
            _ => {}
        }
    }
    depth == 0 && has_aura && bits == 128
}
pub fn discover(model: &str) -> Result<HidDevice, String> {
    let pid = if model.contains("RC71L") {
        "00001ABE"
    } else if model.contains("RC72L") {
        "00001B4C"
    } else {
        return Err("Unknown model".into());
    };
    let expected = format!("HID_ID=0003:00000B05:{pid}");
    let entries = fs::read_dir("/sys/class/hidraw").map_err(|_| "No hidraw devices")?;
    let mut matches = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(n) = name.to_str() else { continue };
        if !n
            .strip_prefix("hidraw")
            .is_some_and(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        let dev = e.path().join("device");
        let info = fs::read_to_string(dev.join("uevent"))
            .unwrap_or_default()
            .to_ascii_uppercase();
        if !info.lines().any(|l| l == expected) {
            continue;
        }
        if fs::read(dev.join("report_descriptor")).is_ok_and(|d| aura_descriptor(&d)) {
            matches.push(PathBuf::from("/dev").join(n));
        }
    }
    if matches.len() != 1 {
        return Err(format!(
            "Expected exactly one supported Aura HID interface; found {}. No raw command sent.",
            matches.len()
        ));
    }
    Ok(HidDevice {
        path: matches.remove(0),
    })
}
pub type Report = [u8; 17];
pub fn effect(
    mode: &str,
    rgb: [u8; 3],
    speed: &str,
    direction: &str,
) -> Result<[Report; 3], String> {
    let m = match mode {
        "static" => 0,
        "breathe" => 1,
        "chroma" => 2,
        "rainbow" => 3,
        _ => return Err("Unsupported effect; choose static, breathe, chroma, or rainbow".into()),
    };
    let speed = match speed {
        "slow" => 0xe1,
        "medium" => 0xe4,
        "fast" => 0xef,
        _ => return Err("Choose slow, medium or fast".into()),
    };
    let direction = match direction {
        "left" => 1,
        "right" => 0,
        _ => return Err("Choose left or right".into()),
    };
    let mut config = [0; 17];
    config[0] = 0x5d;
    config[1] = 0xb3;
    config[3] = m;
    config[4..7].copy_from_slice(&rgb);
    if m != 0 {
        config[7] = speed;
        config[8] = direction;
    }
    let mut commit = [0; 17];
    commit[0] = 0x5d;
    commit[1] = 0xb5;
    let mut apply = [0; 17];
    apply[0] = 0x5d;
    apply[1] = 0xb4;
    Ok([config, commit, apply])
}
pub fn hardware_brightness(n: u32) -> Result<Report, String> {
    if n > 100 {
        return Err("Brightness must be 0..100".into());
    }
    let level = match n {
        0 => 0,
        1..=33 => 1,
        34..=66 => 2,
        _ => 3,
    };
    let mut r = [0; 17];
    r[..5].copy_from_slice(&[0x5d, 0xba, 0xc5, 0xc4, level]);
    Ok(r)
}
pub fn power(p: [bool; 4]) -> Report {
    let mut r = [0; 17];
    r[..4].copy_from_slice(&[0x5d, 0xd1, 0x09, 0x01]);
    r[4] = p
        .iter()
        .enumerate()
        .fold(0u8, |v, (i, b)| v | ((*b as u8) << i));
    r
}
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn ioctl(fd: i32, request: usize, ...) -> i32;
}
impl HidDevice {
    pub fn send(&self, reports: &[Report]) -> Result<(), String> {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = reports;
            return Err("Linux required".into());
        }
        #[cfg(target_os = "linux")]
        {
            let f = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.path)
                .map_err(|e| format!("{}: {e}. No permission; see README.", self.path.display()))?;
            // HIDIOCSFEATURE(17): Linux x86-64 _IOC(_IOC_READ|_IOC_WRITE, 'H', 0x06, 17).
            let request = (3usize << 30) | (17 << 16) | ((b'H' as usize) << 8) | 0x06;
            for report in reports {
                let mut payload = *report;
                let n = unsafe { ioctl(f.as_raw_fd(), request, payload.as_mut_ptr()) };
                if n != 17 {
                    return Err(format!(
                        "Feature report returned {n}: {}. Sequence stopped; physical state may be unknown.",
                        std::io::Error::last_os_error()
                    ));
                }
            }
            Ok(())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effect_bytes() {
        let p = effect("rainbow", [1, 2, 3], "medium", "left").unwrap();
        assert_eq!(&p[0][..9], &[0x5d, 0xb3, 0, 3, 1, 2, 3, 0xe4, 1]);
        assert_eq!(p[1][1], 0xb5);
        assert_eq!(p[2][1], 0xb4);
        assert!(effect("anything", [0; 3], "slow", "left").is_err());
    }
    #[test]
    fn brightness_levels() {
        assert_eq!(hardware_brightness(0).unwrap()[4], 0);
        assert_eq!(hardware_brightness(50).unwrap()[4], 2);
        assert_eq!(hardware_brightness(100).unwrap()[4], 3);
        assert!(hardware_brightness(101).is_err());
    }
    #[test]
    fn power_bits() {
        assert_eq!(power([true, false, false, true])[4], 9);
        assert_eq!(power([false; 4])[4], 0);
    }
    #[test]
    fn descriptor_requires_exact_feature() {
        let d = [
            0x06, 0x31, 0xff, 0x09, 0x79, 0xa1, 1, 0x85, 0x5d, 0x75, 8, 0x95, 16, 0xb1, 2, 0xc0,
        ];
        assert!(aura_descriptor(&d));
        let mut wrong = d;
        wrong[4] = 0x80;
        assert!(!aura_descriptor(&wrong));
        wrong = d;
        wrong[12] = 15;
        assert!(!aura_descriptor(&wrong));
        assert!(!aura_descriptor(&d[..14]));
    }
}
